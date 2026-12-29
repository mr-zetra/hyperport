// SPDX-License-Identifier: GPL-3.0-or-later
//! Guest CPU micro-architectural optimizations for verified retail `1.0.2.1`:
//!
//! - `LARP_PSO_CACHE=0|1` (default `1`): per-thread 2-way 128-set (256-entry)
//!   L1 cache over `0xb5a5d0` (`gfxPsoCache::Lookup`) paired with teardown
//!   generation tracking on `0x2482c70`, keyed on 64-bit content hashes and
//!   proven state-table slot bounds (`blend < 512`, `ds < 270`, `rs < 78`).
//! - `LARP_FAST_SCAN_4DA9EC0=0|1` (default `1`): AVX2 128-byte `vptest` sparse
//!   scan replacing `0x4da9ec0`'s two qword loops (strictly runtime-gated on
//!   `is_x86_feature_detected!("avx2")` so pre-AVX2 CPUs remain safe).

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

const TITLE_IMAGE_BLAKE3: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

const PSO_LOOKUP_RVA: usize = 0x00b5_a5d0;
const PSO_LOOKUP_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];

const PSO_TEARDOWN_RVA: usize = 0x0248_2c70;
const PSO_TEARDOWN_PROLOGUE: [u8; 6] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53];

const PSO_TABLE_CAP_RVA: usize = 0x075d_5ad8;
const PSO_TABLE_PTR_RVA: usize = 0x075d_5ae0;
const BLEND_TBL_RVA: usize = 0x075a_7ee0;
const DS_TBL_RVA: usize = 0x075a_58d0;
const RS_TBL_RVA: usize = 0x075a_5080;
const DS_FALLBACK_RVA: usize = 0x09dd_6f40;

const BLEND_TBL_CAP: usize = 512;
const DS_TBL_CAP: usize = 270;
const RS_TBL_CAP: usize = 78;

const PSO_SETS: usize = 128;
const PSO_GEN_MASK: u64 = (1u64 << 40) - 1;

static TITLE_BASE: AtomicUsize = AtomicUsize::new(0);
static ORIG_PSO_LOOKUP: AtomicUsize = AtomicUsize::new(0);
static ORIG_PSO_TEARDOWN: AtomicUsize = AtomicUsize::new(0);

static PSO_GEN: AtomicU64 = AtomicU64::new(1);
static TABLE_WAS_NONEMPTY: AtomicBool = AtomicBool::new(false);
static PSO_CACHE_VERIFY: AtomicBool = AtomicBool::new(false);
static PSO_PARITY_OK: AtomicU64 = AtomicU64::new(0);
static PSO_PARITY_MISMATCH: AtomicU64 = AtomicU64::new(0);

fn parse_bool_str(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "false" | "off" | "no" => Some(false),
        "1" | "true" | "on" | "yes" => Some(true),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LeverConfig {
    pso_on: bool,
    pso_verify: bool,
    scan_on: bool,
}

impl LeverConfig {
    fn from_lookup(mut get: impl FnMut(&str) -> Option<String>) -> Self {
        let mut flag = |name: &str| get(name).as_deref().and_then(parse_bool_str);
        Self {
            pso_on: flag("LARP_PSO_CACHE").unwrap_or(true),
            pso_verify: flag("LARP_PSO_CACHE_VERIFY").unwrap_or(false),
            scan_on: flag("LARP_FAST_SCAN_4DA9EC0").unwrap_or(true),
        }
    }

    fn any_enabled(self) -> bool {
        self.pso_on || self.scan_on
    }
}

#[inline(always)]
fn bump_pso_gen(counter: &AtomicU64) -> u64 {
    let mut cur = counter.load(Ordering::Acquire);
    loop {
        let mut next = (cur.wrapping_add(1)) & PSO_GEN_MASK;
        if next == 0 {
            next = 1;
        }
        match counter.compare_exchange_weak(cur, next, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return next,
            Err(actual) => cur = actual,
        }
    }
}

#[inline(always)]
fn load_pso_gen(counter: &AtomicU64) -> u64 {
    let g = counter.load(Ordering::Acquire) & PSO_GEN_MASK;
    if g == 0 { 1 } else { g }
}

#[repr(C, align(64))]
#[derive(Clone, Copy, Default)]
struct PsoEntry {
    prog_hash: u64,
    blend_hash: u64,
    ds_hash: u64,
    rs_hash: u64,
    tail_hi: u64,
    tail_lo_gen: u64,
    pso: usize,
    _pad: usize,
}

const _: () = {
    assert!(std::mem::size_of::<PsoEntry>() == 64);
    assert!(std::mem::align_of::<PsoEntry>() == 64);
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct PsoKey {
    prog_hash: u64,
    blend_hash: u64,
    ds_hash: u64,
    rs_hash: u64,
    tail_hi: u64,
    tail_lo_gen: u64,
}

impl PsoKey {
    #[inline(always)]
    fn set_index(&self) -> usize {
        let mut h = self.prog_hash
            ^ self.blend_hash.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ self.ds_hash.wrapping_mul(0xbf58_476d_1ce4_e5b9)
            ^ self.rs_hash.wrapping_mul(0x94d0_49bb_1331_11eb)
            ^ self.tail_hi.wrapping_mul(0x517c_c1b7_2722_0a95)
            ^ (self.tail_lo_gen & 0x00FF_FFFF).wrapping_mul(0x2545_f491_4f6c_dd1d);
        h ^= h >> 32;
        h ^= h >> 16;
        (h as usize) & (PSO_SETS - 1)
    }

    #[inline(always)]
    fn matches(&self, e: &PsoEntry) -> bool {
        e.tail_lo_gen == self.tail_lo_gen
            && e.prog_hash == self.prog_hash
            && e.blend_hash == self.blend_hash
            && e.ds_hash == self.ds_hash
            && e.rs_hash == self.rs_hash
            && e.tail_hi == self.tail_hi
    }
}

struct PsoCache {
    sets: [[PsoEntry; 2]; PSO_SETS],
    lru: [u8; PSO_SETS],
}

impl PsoCache {
    fn new() -> Self {
        Self {
            sets: [[PsoEntry::default(); 2]; PSO_SETS],
            lru: [0; PSO_SETS],
        }
    }

    #[inline(always)]
    fn lookup(&mut self, set_idx: usize, key: &PsoKey) -> usize {
        let set = &self.sets[set_idx];
        let lru = self.lru[set_idx] as usize;
        let recent = &set[lru ^ 1];
        if key.matches(recent) {
            return recent.pso;
        }
        if key.matches(&set[lru]) {
            self.lru[set_idx] ^= 1;
            return set[lru].pso;
        }
        0
    }

    #[inline(always)]
    fn insert(&mut self, set_idx: usize, key: &PsoKey, pso: usize) {
        let way = if key.matches(&self.sets[set_idx][0]) {
            0
        } else if key.matches(&self.sets[set_idx][1]) {
            1
        } else {
            (self.lru[set_idx] & 1) as usize
        };
        self.sets[set_idx][way] = PsoEntry {
            prog_hash: key.prog_hash,
            blend_hash: key.blend_hash,
            ds_hash: key.ds_hash,
            rs_hash: key.rs_hash,
            tail_hi: key.tail_hi,
            tail_lo_gen: key.tail_lo_gen,
            pso,
            _pad: 0,
        };
        self.lru[set_idx] = (way ^ 1) as u8;
    }
}

thread_local! {
    static TL_PSO_CACHE: RefCell<Option<Box<PsoCache>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
struct GuestPsoTables {
    table_cap: *const u32,
    table_ptr: *const usize,
    blend_tbl: *const *const u8,
    ds_tbl: *const *const u8,
    rs_tbl: *const *const u8,
    ds_fallback: *const u16,
}

impl GuestPsoTables {
    #[inline(always)]
    fn from_base(base: usize) -> Self {
        Self {
            table_cap: (base + PSO_TABLE_CAP_RVA) as *const u32,
            table_ptr: (base + PSO_TABLE_PTR_RVA) as *const usize,
            blend_tbl: (base + BLEND_TBL_RVA) as *const *const u8,
            ds_tbl: (base + DS_TBL_RVA) as *const *const u8,
            rs_tbl: (base + RS_TBL_RVA) as *const *const u8,
            ds_fallback: (base + DS_FALLBACK_RVA) as *const u16,
        }
    }

    #[inline(always)]
    unsafe fn table_live(&self) -> bool {
        // SAFETY: caller guarantees mapped title globals for the live process.
        let cap = unsafe { self.table_cap.read_volatile() };
        let ptr = unsafe { self.table_ptr.read_volatile() };
        cap != 0 && ptr != 0
    }

    #[inline(always)]
    unsafe fn extract_key(&self, desc: *const u8, pso_gen: u64) -> Option<PsoKey> {
        if desc.is_null() {
            return None;
        }
        // SAFETY: valid 32-byte guest PSO descriptor from `0xb5a5d0` caller.
        let prog = unsafe { (desc as *const *const u8).read() };
        if prog.is_null() {
            return None;
        }
        let extra = unsafe { (desc.add(8) as *const *const u8).read() };
        if !extra.is_null() {
            let prog8 = unsafe { (prog.add(8) as *const *const u8).read() };
            if !prog8.is_null() && unsafe { (*prog8.add(0x56) & 0x10) == 0 } {
                return None;
            }
        }

        let blend_slot = usize::from(unsafe { (desc.add(0x10) as *const u16).read_unaligned() });
        if blend_slot >= BLEND_TBL_CAP {
            return None;
        }
        let tail_hi = unsafe { (desc.add(0x18) as *const u64).read_unaligned() };
        let dsv_format = (tail_hi >> 56) as u8;
        let ds_slot = if dsv_format == 0 {
            usize::from(unsafe { self.ds_fallback.read_volatile() })
        } else {
            usize::from(unsafe { (desc.add(0x12) as *const u16).read_unaligned() })
        };
        if ds_slot >= DS_TBL_CAP {
            return None;
        }
        let rs_slot = usize::from(unsafe { *desc.add(0x14) });
        if rs_slot >= RS_TBL_CAP {
            return None;
        }

        let blend_ptr = unsafe { self.blend_tbl.add(blend_slot).read_volatile() };
        if blend_ptr.is_null() {
            return None;
        }
        let ds_ptr = unsafe { self.ds_tbl.add(ds_slot).read_volatile() };
        if ds_ptr.is_null() {
            return None;
        }
        let rs_ptr = unsafe { self.rs_tbl.add(rs_slot).read_volatile() };
        if rs_ptr.is_null() {
            return None;
        }

        let prog_hash = unsafe { (prog.add(0x68) as *const u64).read() };
        let blend_hash = unsafe { (blend_ptr.add(8) as *const u64).read() };
        let ds_hash = unsafe { (ds_ptr.add(8) as *const u64).read() };
        let rs_hash = unsafe { (rs_ptr.add(8) as *const u64).read() };

        let b15 = u64::from(unsafe { *desc.add(0x15) & 0x7f });
        let b16 = u64::from(unsafe { *desc.add(0x16) });
        let b17 = u64::from(unsafe { *desc.add(0x17) });
        let tail_lo_gen = b15 | (b16 << 8) | (b17 << 16) | (pso_gen << 24);

        Some(PsoKey {
            prog_hash,
            blend_hash,
            ds_hash,
            rs_hash,
            tail_hi,
            tail_lo_gen,
        })
    }
}

trait PsoCacheAccess {
    fn try_with_cache<R>(&mut self, f: impl FnOnce(&mut PsoCache) -> R) -> Option<R>;
}

struct TlsPsoCache;

impl PsoCacheAccess for TlsPsoCache {
    #[inline(always)]
    fn try_with_cache<R>(&mut self, f: impl FnOnce(&mut PsoCache) -> R) -> Option<R> {
        TL_PSO_CACHE
            .try_with(|cell| {
                let mut guard = cell.try_borrow_mut().ok()?;
                let cache = guard.get_or_insert_with(|| Box::new(PsoCache::new()));
                Some(f(cache))
            })
            .ok()
            .flatten()
    }
}

#[cfg(test)]
impl PsoCacheAccess for &mut PsoCache {
    #[inline(always)]
    fn try_with_cache<R>(&mut self, f: impl FnOnce(&mut PsoCache) -> R) -> Option<R> {
        Some(f(self))
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn pso_lookup_with<C, FO>(
    tables: &GuestPsoTables,
    pso_gen: &AtomicU64,
    was_nonempty: &AtomicBool,
    verify_parity: bool,
    cache: &mut C,
    desc: *const u8,
    sync_compile: u8,
    orig: FO,
) -> usize
where
    C: PsoCacheAccess,
    FO: FnOnce(*const u8, u8) -> usize,
{
    if !unsafe { tables.table_live() } {
        if was_nonempty.swap(false, Ordering::AcqRel) {
            bump_pso_gen(pso_gen);
        }
        return orig(desc, sync_compile);
    }
    if sync_compile != 0 {
        return orig(desc, sync_compile);
    }
    if !was_nonempty.load(Ordering::Relaxed) {
        was_nonempty.store(true, Ordering::Relaxed);
    }

    let gen_before = load_pso_gen(pso_gen);
    let Some(key) = (unsafe { tables.extract_key(desc, gen_before) }) else {
        return orig(desc, sync_compile);
    };

    let set = key.set_index();
    let hit = cache.try_with_cache(|c| c.lookup(set, &key)).unwrap_or(0);
    if hit != 0 && load_pso_gen(pso_gen) == gen_before {
        if !verify_parity {
            return hit;
        }
        let actual = orig(desc, sync_compile);
        if actual == hit {
            PSO_PARITY_OK.fetch_add(1, Ordering::Relaxed);
        } else {
            let n = PSO_PARITY_MISMATCH.fetch_add(1, Ordering::Relaxed) + 1;
            if n <= 16 {
                tracing::warn!(
                    cached = format_args!("{hit:#x}"),
                    actual = format_args!("{actual:#x}"),
                    mismatches = n,
                    "title_opt: LARP_PSO_CACHE_VERIFY mismatch"
                );
            }
        }
        return actual;
    }

    let pso = orig(desc, sync_compile);
    if pso != 0 && unsafe { tables.table_live() } {
        let gen_after = load_pso_gen(pso_gen);
        if gen_after == gen_before
            && let Some(key_after) = (unsafe { tables.extract_key(desc, gen_after) })
            && key_after == key
        {
            let _ = cache.try_with_cache(|c| c.insert(set, &key, pso));
        }
    }
    pso
}

unsafe extern "C" fn hook_pso_lookup(desc: *const u8, sync_compile: u8) -> usize {
    // SAFETY: detour trampoline for `0xb5a5d0`.
    let orig: unsafe extern "C" fn(*const u8, u8) -> usize =
        unsafe { std::mem::transmute(ORIG_PSO_LOOKUP.load(Ordering::Acquire)) };
    let base = TITLE_BASE.load(Ordering::Relaxed);
    let tables = GuestPsoTables::from_base(base);

    unsafe {
        pso_lookup_with(
            &tables,
            &PSO_GEN,
            &TABLE_WAS_NONEMPTY,
            PSO_CACHE_VERIFY.load(Ordering::Relaxed),
            &mut TlsPsoCache,
            desc,
            sync_compile,
            |d, sc| orig(d, sc),
        )
    }
}

unsafe extern "C" fn hook_pso_teardown() {
    bump_pso_gen(&PSO_GEN);
    TABLE_WAS_NONEMPTY.store(false, Ordering::Release);
    // SAFETY: detour trampoline for `0x2482c70`.
    let orig: unsafe extern "C" fn() =
        unsafe { std::mem::transmute(ORIG_PSO_TEARDOWN.load(Ordering::Acquire)) };
    unsafe { orig() };
    bump_pso_gen(&PSO_GEN);
}

fn install_pso_cache(base: usize) {
    let lookup_target = base + PSO_LOOKUP_RVA;
    let teardown_target = base + PSO_TEARDOWN_RVA;
    // SAFETY: mapped title code in the loaded image before title threads start.
    let lookup_ok = unsafe {
        std::slice::from_raw_parts(lookup_target as *const u8, PSO_LOOKUP_PROLOGUE.len())
    } == PSO_LOOKUP_PROLOGUE;
    let teardown_ok = unsafe {
        std::slice::from_raw_parts(teardown_target as *const u8, PSO_TEARDOWN_PROLOGUE.len())
    } == PSO_TEARDOWN_PROLOGUE;
    if !lookup_ok || !teardown_ok {
        tracing::warn!(
            lookup_ok,
            teardown_ok,
            "title_opt: PSO prologue mismatch; leaving LARP_PSO_CACHE off"
        );
        return;
    }
    // SAFETY: verified whole-instruction prologues with no RIP-relative operands.
    if let Err(e) = unsafe {
        larp_loader::detour(
            teardown_target,
            &PSO_TEARDOWN_PROLOGUE,
            &[],
            hook_pso_teardown as *const () as usize,
            &ORIG_PSO_TEARDOWN,
        )
    } {
        tracing::warn!("title_opt: teardown hook skipped: {e}");
        return;
    }
    // SAFETY: verified whole-instruction prologue before title threads start.
    match unsafe {
        larp_loader::detour(
            lookup_target,
            &PSO_LOOKUP_PROLOGUE,
            &[],
            hook_pso_lookup as *const () as usize,
            &ORIG_PSO_LOOKUP,
        )
    } {
        Ok(()) => tracing::info!(
            lookup = format_args!("{PSO_LOOKUP_RVA:#x}"),
            teardown = format_args!("{PSO_TEARDOWN_RVA:#x}"),
            sets = PSO_SETS,
            ways = 2,
            entry_bytes = std::mem::size_of::<PsoEntry>(),
            "title_opt: content-keyed lock-free PSO L1 cache active (LARP_PSO_CACHE=1)"
        ),
        Err(e) => tracing::warn!("title_opt: PSO lookup hook skipped: {e}"),
    }
}

const SCAN_4DA9EC0_RVA: usize = 0x04da_9ec0;
const SCAN_4DA9EC0_PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28];
const SCAN_4DA9EC0_FULL_BODY: [u8; 129] = [
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE, 0xE8, 0x42, 0x0B, 0x0E, 0x00, 0xBF, 0x40,
    0xDB, 0x00, 0x00, 0x66, 0x66, 0x66, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x48, 0x8B, 0x14, 0x3E, 0x48, 0x85, 0xD2, 0x75, 0x0F, 0x48, 0x83, 0xC7, 0x08, 0x48, 0x81, 0xFF,
    0x00, 0xE8, 0x00, 0x00, 0x75, 0xEA, 0xEB, 0x12, 0x48, 0x89, 0xF1, 0xE8, 0x50, 0x00, 0x00, 0x00,
    0x48, 0xC7, 0x04, 0x3E, 0x00, 0x00, 0x00, 0x00, 0xEB, 0xDF, 0xBF, 0x00, 0xE8, 0x00, 0x00, 0x90,
    0x48, 0x8B, 0x14, 0x3E, 0x48, 0x85, 0xD2, 0x75, 0x0F, 0x48, 0x83, 0xC7, 0x08, 0x48, 0x81, 0xFF,
    0x80, 0x21, 0x01, 0x00, 0x75, 0xEA, 0xEB, 0x12, 0x48, 0x89, 0xF1, 0xE8, 0x20, 0x00, 0x00, 0x00,
    0x48, 0xC7, 0x04, 0x3E, 0x00, 0x00, 0x00, 0x00, 0xEB, 0xDF, 0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E,
    0xC3,
];
const SCAN_4DA9EC0_SETUP_RVA: usize = 0x04e8_aa10;
const SCAN_4DA9EC0_CB_RVA: usize = 0x04da_9f50;
static ORIG_SCAN_4DA9EC0: AtomicUsize = AtomicUsize::new(0);

#[target_feature(enable = "avx2")]
unsafe fn scan_sparse_qwords_avx2(gctx: *mut u8, cb: unsafe extern "system" fn(*mut u8, usize)) {
    use std::arch::x86_64::*;
    let mut ptr = unsafe { gctx.add(0xdb40) as *mut usize };
    let end128 = unsafe { gctx.add(0xdb40 + 140 * 128) as *mut usize };
    while ptr < end128 {
        let v0 = unsafe { _mm256_loadu_si256(ptr as *const __m256i) };
        let v1 = unsafe { _mm256_loadu_si256(ptr.add(4) as *const __m256i) };
        let v2 = unsafe { _mm256_loadu_si256(ptr.add(8) as *const __m256i) };
        let v3 = unsafe { _mm256_loadu_si256(ptr.add(12) as *const __m256i) };
        let any = _mm256_or_si256(_mm256_or_si256(v0, v1), _mm256_or_si256(v2, v3));
        if _mm256_testz_si256(any, any) == 0 {
            for k in 0..16usize {
                let slot = unsafe { ptr.add(k) };
                let val = unsafe { slot.read_unaligned() };
                if val != 0 {
                    unsafe {
                        cb(gctx, val);
                        slot.write_unaligned(0);
                    }
                }
            }
        }
        ptr = unsafe { ptr.add(16) };
    }
    let v0 = unsafe { _mm256_loadu_si256(ptr as *const __m256i) };
    let v1 = unsafe { _mm256_loadu_si256(ptr.add(4) as *const __m256i) };
    let any = _mm256_or_si256(v0, v1);
    if _mm256_testz_si256(any, any) == 0 {
        for k in 0..8usize {
            let slot = unsafe { ptr.add(k) };
            let val = unsafe { slot.read_unaligned() };
            if val != 0 {
                unsafe {
                    cb(gctx, val);
                    slot.write_unaligned(0);
                }
            }
        }
    }
}

unsafe extern "system" fn hook_scan_4da9ec0(gctx: *mut u8) {
    let base = TITLE_BASE.load(Ordering::Acquire);
    // SAFETY: verified retail function addresses with these signatures.
    let setup: unsafe extern "system" fn(*mut u8) = unsafe { std::mem::transmute(base + SCAN_4DA9EC0_SETUP_RVA) };
    let cb: unsafe extern "system" fn(*mut u8, usize) = unsafe { std::mem::transmute(base + SCAN_4DA9EC0_CB_RVA) };
    // SAFETY: AVX2 was verified by CPUID at install time.
    unsafe {
        setup(gctx);
        scan_sparse_qwords_avx2(gctx, cb);
    }
}

fn install_fast_scan_4da9ec0(base: usize) {
    if !std::arch::is_x86_feature_detected!("avx2") {
        tracing::info!("title_opt: 0x4da9ec0 AVX2 sparse scan skipped (CPU has no AVX2; keeping scalar path)");
        return;
    }
    let target = base + SCAN_4DA9EC0_RVA;
    // SAFETY: mapped retail title image before any title thread runs.
    let body = unsafe { std::slice::from_raw_parts(target as *const u8, SCAN_4DA9EC0_FULL_BODY.len()) };
    if body != SCAN_4DA9EC0_FULL_BODY {
        tracing::warn!("title_opt: 0x4da9ec0 AVX2 scan skipped (full 129-byte body mismatch)");
        return;
    }
    // SAFETY: verified prologue of whole instructions before title threads run.
    match unsafe {
        larp_loader::detour(
            target,
            &SCAN_4DA9EC0_PROLOGUE,
            &[],
            hook_scan_4da9ec0 as *const () as usize,
            &ORIG_SCAN_4DA9EC0,
        )
    } {
        Ok(()) => tracing::info!(
            target = format_args!("{SCAN_4DA9EC0_RVA:#x}"),
            "title_opt: AVX2 128B vptest sparse scan installed (LARP_FAST_SCAN_4DA9EC0=1)"
        ),
        Err(e) => tracing::warn!("title_opt: 0x4da9ec0 AVX2 scan skipped: {e}"),
    }
}

/// Installs guest CPU PSO lookup cache and AVX2 sparse scan optimizations on
/// verified retail `1.0.2.1`. Safe alongside `larp_loader::title_cpu` and on
/// non-AVX2 CPUs (`i7-2600K` / older Pentium/Xeon/AMD).
pub fn install(blake3_hex: &str, base: usize, info: &larp_pe::ImageInfo) {
    let cfg = LeverConfig::from_lookup(|name| std::env::var(name).ok());
    PSO_CACHE_VERIFY.store(cfg.pso_verify, Ordering::Release);
    tracing::info!(
        "title_opt: LARP_PSO_CACHE={} LARP_PSO_CACHE_VERIFY={} LARP_FAST_SCAN_4DA9EC0={}",
        u8::from(cfg.pso_on),
        u8::from(cfg.pso_verify),
        u8::from(cfg.scan_on),
    );
    if !cfg.any_enabled() || blake3_hex != TITLE_IMAGE_BLAKE3 || info.size_of_image == 0 {
        return;
    }
    TITLE_BASE.store(base, Ordering::Release);
    if cfg.pso_on {
        install_pso_cache(base);
    }
    if cfg.scan_on {
        install_fast_scan_4da9ec0(base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_scan_matches_retail_loop_when_avx2_present() {
        if !std::arch::is_x86_feature_detected!("avx2") {
            return;
        }
        thread_local! {
            static SEEN: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
        }
        unsafe extern "system" fn record(gctx: *mut u8, val: usize) {
            SEEN.with(|s| s.borrow_mut().push((gctx as usize, val)));
        }
        let mut rng = 0x4da9_ec00_dead_beefu64;
        for density in [0u64, 1, 3, 17, 255] {
            let mut ctx = vec![0usize; 0x12200 / 8];
            let mut want = Vec::new();
            for slot in (0xdb40 / 8)..(0x12180 / 8) {
                rng = rng.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
                if density != 0 && (rng >> 56) < density {
                    ctx[slot] = (rng | 1) as usize;
                    want.push(ctx[slot]);
                }
            }
            ctx[0xdb40 / 8 - 1] = 0x1111;
            ctx[0x12180 / 8] = 0x2222;
            let gctx = ctx.as_mut_ptr().cast::<u8>();
            SEEN.with(|s| s.borrow_mut().clear());
            unsafe { scan_sparse_qwords_avx2(gctx, record) };
            let seen: Vec<usize> = SEEN.with(|s| {
                s.borrow()
                    .iter()
                    .map(|&(g, v)| {
                        assert_eq!(g, gctx as usize);
                        v
                    })
                    .collect()
            });
            assert_eq!(seen, want, "density {density}");
            assert!(ctx[(0xdb40 / 8)..(0x12180 / 8)].iter().all(|&v| v == 0));
            assert_eq!((ctx[0xdb40 / 8 - 1], ctx[0x12180 / 8]), (0x1111, 0x2222));
        }
    }

    #[test]
    fn pso_cache_hits_and_teardown_gen_bumps_invalidate() {
        let mut cache = PsoCache::new();
        let pso_gen = AtomicU64::new(1);
        let key = PsoKey {
            prog_hash: 0x1234,
            blend_hash: 0x5678,
            ds_hash: 0x9abc,
            rs_hash: 0xdef0,
            tail_hi: 0xaa55,
            tail_lo_gen: 1u64 << 24,
        };
        let set = key.set_index();
        assert_eq!(cache.lookup(set, &key), 0);
        cache.insert(set, &key, 0xdead_beef);
        assert_eq!(cache.lookup(set, &key), 0xdead_beef);
        let next_gen = bump_pso_gen(&pso_gen);
        assert_eq!(next_gen, 2);
        let stale_key = PsoKey { tail_lo_gen: next_gen << 24, ..key };
        assert_eq!(cache.lookup(stale_key.set_index(), &stale_key), 0);
    }
}
