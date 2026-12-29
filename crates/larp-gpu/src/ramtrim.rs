//! Bounded background trimmer of the driver shader cache's resident pages
//! (`LARP_RAM_TRIM`, default on; `0`/`off`/`false`/`no` turns it off).
//!
//! NVIDIA's D3D12 shader cache (`*.nvph` under `NVIDIA\DXCache`, plus
//! `D3DSCache` / `GLCache` / AMD `DXCache`) stays mapped as clean, read-only
//! file views (`MEM_MAPPED`) of several GB after shader warm-up. Those pages
//! count against the process working set and push Windows to page out private
//! game and runtime allocations first.
//!
//! On a lowest-priority thread poked from `crate::host`'s once-a-second sweep,
//! the trimmer walks the address space and calls `VirtualUnlock` on mapped
//! driver cache views in bounded slices (`SLICE_BYTES` = 4 MiB, `BUDGET` = 2 ms
//! per poke), moving clean pages onto the standby list without unmapping them
//! and pausing whenever pipelines are compiling.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

const SLICE_BYTES: usize = 4 << 20;
const PRESSURE_SLICE_BYTES: usize = 16 << 20;
const BUDGET: Duration = Duration::from_millis(2);
const PRESSURE_BUDGET: Duration = Duration::from_millis(8);
const MIN_VIEW_BYTES: usize = 16 << 20;
const PASS_INTERVAL: Duration = Duration::from_secs(15);
const PRESSURE_PASS_INTERVAL: Duration = Duration::from_secs(5);
const HIGH_RAM_PASS_INTERVAL: Duration = Duration::from_secs(60);
const HIGH_RAM_TOTAL_MB: u64 = 20 * 1024;
const LOW_RAM_MB: u64 = 4096;
const PRESSURE_RAM_MB: u64 = 2048;
const HIGH_RAM_LOW_MB: u64 = 6144;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = parse_enabled(std::env::var("LARP_RAM_TRIM").ok().as_deref());
        tracing::info!(on, "perf: driver shader-cache working-set trimmer (LARP_RAM_TRIM, default on)");
        on
    })
}

fn parse_enabled(raw: Option<&str>) -> bool {
    crate::perf_flags::default_on_flag(raw)
}

fn is_driver_cache_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".nvph")
        || lower.contains("\\nvidia\\dxcache\\")
        || lower.contains("\\nvidia\\glcache\\")
        || lower.contains("\\d3dscache\\")
        || lower.contains("\\amd\\dxcache\\")
}

fn pipelines_busy() -> bool {
    let [_, _, making, waiting] = crate::pipeline::host_counts();
    making != 0 || waiting != 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Region {
    base: usize,
    end: usize,
    trim: bool,
}

#[derive(Debug)]
struct Walk {
    cursor: usize,
    pass_done: Option<Instant>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Tick {
    unlocked: usize,
    wrapped: bool,
}

impl Walk {
    fn new() -> Self {
        Self { cursor: 0, pass_done: None }
    }

    fn due(&self, now: Instant, low_ram: impl FnOnce() -> bool) -> bool {
        let interval = if high_ram_system() { HIGH_RAM_PASS_INTERVAL } else { PASS_INTERVAL };
        self.cursor != 0 || self.pass_done.is_none_or(|t| now.duration_since(t) >= interval) || low_ram()
    }

    #[cfg(test)]
    fn step(
        &mut self,
        out_of_time: impl FnMut() -> bool,
        busy: impl FnMut() -> bool,
        query: impl FnMut(usize) -> Option<Region>,
        unlock: impl FnMut(usize, usize),
    ) -> Tick {
        self.step_with_slice(SLICE_BYTES, out_of_time, busy, query, unlock)
    }

    fn step_with_slice(
        &mut self,
        slice_bytes: usize,
        mut out_of_time: impl FnMut() -> bool,
        mut busy: impl FnMut() -> bool,
        mut query: impl FnMut(usize) -> Option<Region>,
        mut unlock: impl FnMut(usize, usize),
    ) -> Tick {
        let slice_bytes = slice_bytes.max(SLICE_BYTES);
        let mut tick = Tick::default();
        loop {
            if out_of_time() || busy() {
                return tick;
            }
            let Some(region) = query(self.cursor).filter(|r| r.end > r.base && r.end > self.cursor) else {
                self.cursor = 0;
                tick.wrapped = true;
                return tick;
            };
            if region.trim {
                let mut at = self.cursor.max(region.base);
                while at < region.end {
                    if out_of_time() || busy() {
                        self.cursor = at;
                        return tick;
                    }
                    let len = (region.end - at).min(slice_bytes);
                    unlock(at, len);
                    tick.unlocked += len;
                    at += len;
                }
            }
            self.cursor = region.end;
        }
    }
}

static POKE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn poke() {
    if !enabled() || pipelines_busy() {
        return;
    }
    let pair = POKE.get_or_init(|| (Mutex::new(false), Condvar::new()));
    if !STARTED.swap(true, Ordering::AcqRel)
        && let Err(error) = std::thread::Builder::new().name("larp-ramtrim".into()).spawn(worker)
    {
        tracing::warn!(%error, "ramtrim: no thread, the driver cache's pages stay resident");
        return;
    }
    if let Ok(mut pending) = pair.0.try_lock() {
        *pending = true;
        pair.1.notify_one();
    }
}

#[cfg(windows)]
fn high_ram_system() -> bool {
    static HIGH: OnceLock<bool> = OnceLock::new();
    *HIGH.get_or_init(|| win::total_ram_mb() >= HIGH_RAM_TOTAL_MB)
}

#[cfg(not(windows))]
fn high_ram_system() -> bool {
    false
}

#[cfg(windows)]
fn worker() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
    // SAFETY: valid call on current thread.
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
    }
    let Some(pair) = POKE.get() else { return };
    let mut walk = Walk::new();
    let mut total_mib: u64 = 0;
    let mut names = win::Names::default();
    loop {
        {
            let mut pending = pair.0.lock().unwrap_or_else(|e| e.into_inner());
            while !*pending {
                pending = pair.1.wait(pending).unwrap_or_else(|e| e.into_inner());
            }
            *pending = false;
        }
        static START: OnceLock<Instant> = OnceLock::new();
        let started_at = *START.get_or_init(Instant::now);
        let avail_mb = win::available_ram_mb();
        let low_threshold = if high_ram_system() { HIGH_RAM_LOW_MB } else { LOW_RAM_MB };
        let acute_pressure = avail_mb < PRESSURE_RAM_MB;
        // Defer non-critical background trimming during the initial 15 s on <= 16 GiB
        // RAM systems so shader/pipeline warmup avoids unnecessary page-fault churn.
        let startup_defer = !high_ram_system()
            && !acute_pressure
            && started_at.elapsed() < PASS_INTERVAL;
        if startup_defer || pipelines_busy() || !walk.due(Instant::now(), || avail_mb < low_threshold) {
            continue;
        }
        let budget = if acute_pressure { PRESSURE_BUDGET } else { BUDGET };
        let slice_bytes = if acute_pressure { PRESSURE_SLICE_BYTES } else { SLICE_BYTES };
        let began = Instant::now();
        let tick = walk.step_with_slice(
            slice_bytes,
            || began.elapsed() >= budget,
            pipelines_busy,
            |at| win::region(at, &mut names),
            |at, len| win::unlock(at, len),
        );
        if tick.wrapped {
            // Re-arm quicker under acute (<2 GiB) RAM pressure by aging pass_done back.
            let done_at = Instant::now();
            walk.pass_done = Some(if acute_pressure {
                done_at.checked_sub(PASS_INTERVAL - PRESSURE_PASS_INTERVAL).unwrap_or(done_at)
            } else {
                done_at
            });
            names.clear();
        }
        if tick.unlocked > 0 {
            total_mib += (tick.unlocked as u64) >> 20;
            tracing::debug!(
                slice_mib = tick.unlocked >> 20,
                total_mib,
                "ramtrim: driver shader-cache pages taken out of the working set"
            );
        }
    }
}

#[cfg(not(windows))]
fn worker() {}

#[cfg(windows)]
mod win {
    use super::{MIN_VIEW_BYTES, Region, is_driver_cache_path};
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY,
        PAGE_READWRITE, VirtualQuery, VirtualUnlock,
    };
    use windows_sys::Win32::System::ProcessStatus::K32GetMappedFileNameW;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    #[derive(Default)]
    pub(super) struct Names(crate::host::FastMap<usize, bool>);

    impl Names {
        pub(super) fn clear(&mut self) {
            self.0.clear();
        }
    }

    pub(super) fn total_ram_mb() -> u64 {
        // SAFETY: plain struct zeroed with `dwLength` initialized.
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: valid MEMORYSTATUSEX pointer.
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 { mem.ullTotalPhys >> 20 } else { 0 }
    }

    pub(super) fn available_ram_mb() -> u64 {
        // SAFETY: plain struct zeroed with `dwLength` initialized.
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: valid MEMORYSTATUSEX pointer.
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 { mem.ullAvailPhys >> 20 } else { u64::MAX }
    }

    pub(super) fn region(at: usize, names: &mut Names) -> Option<Region> {
        // SAFETY: plain struct written by VirtualQuery.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: querying current process address space.
        let got = unsafe { VirtualQuery(at as *const _, &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) };
        if got == 0 || mbi.RegionSize == 0 {
            return None;
        }
        let base = mbi.BaseAddress as usize;
        let end = base.saturating_add(mbi.RegionSize);
        let candidate = mbi.State == MEM_COMMIT
            && mbi.Type == MEM_MAPPED
            && mbi.RegionSize >= MIN_VIEW_BYTES
            && mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
            && matches!(mbi.Protect & 0xff, PAGE_READONLY | PAGE_READWRITE);
        let trim = candidate
            && *names.0.entry(mbi.AllocationBase as usize).or_insert_with(|| {
                let mut name = [0u16; 512];
                // SAFETY: current process handle and valid fixed buffer.
                let n = unsafe {
                    K32GetMappedFileNameW(GetCurrentProcess(), mbi.AllocationBase, name.as_mut_ptr(), name.len() as u32)
                } as usize;
                n > 0 && n <= name.len() && is_driver_cache_path(&String::from_utf16_lossy(&name[..n]))
            });
        Some(Region { base, end, trim })
    }

    pub(super) fn unlock(at: usize, len: usize) {
        // SAFETY: committed read-only mapped file view in this process.
        unsafe {
            VirtualUnlock(at as *const _, len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimmer_is_on_unless_turned_off() {
        for on in [None, Some(""), Some("1"), Some(" 1 "), Some("on"), Some("TRUE"), Some("yes"), Some("2")] {
            assert!(parse_enabled(on), "{on:?}");
        }
        for off in ["0", " 0 ", "off", "OFF", "false", "no", "No"] {
            assert!(!parse_enabled(Some(off)), "{off:?}");
        }
    }

    #[test]
    fn identifies_driver_cache_paths_only() {
        assert!(is_driver_cache_path(
            r"\Device\HarddiskVolume3\Users\foo\AppData\LocalLow\NVIDIA\PerDriverVersion\DXCache\abc.nvph"
        ));
        assert!(is_driver_cache_path(r"\Device\HarddiskVolume3\Users\foo\AppData\Local\NVIDIA\DXCache\xyz.toc"));
        assert!(is_driver_cache_path(r"\Device\HarddiskVolume3\Users\foo\AppData\Local\NVIDIA\GLCache\xyz.bin"));
        assert!(is_driver_cache_path(r"\Device\HarddiskVolume3\Users\foo\AppData\Local\D3DSCache\foo.val"));
        assert!(!is_driver_cache_path(r"\Device\HarddiskVolume3\game\title_app.exe"));
        assert!(!is_driver_cache_path(r"\Device\HarddiskVolume3\Windows\System32\d3d12.dll"));
    }

    const MIB: usize = 1 << 20;

    fn space() -> Vec<Region> {
        vec![
            Region { base: 0, end: 64 * MIB, trim: false },
            Region { base: 64 * MIB, end: 74 * MIB, trim: true },
            Region { base: 74 * MIB, end: 80 * MIB, trim: false },
            Region { base: 80 * MIB, end: 88 * MIB, trim: true },
        ]
    }

    fn query(space: &[Region]) -> impl FnMut(usize) -> Option<Region> + '_ {
        |at| space.iter().copied().find(|r| r.base <= at && at < r.end)
    }

    #[test]
    fn a_whole_pass_unlocks_only_trimmable_views_in_bounded_slices() {
        let space = space();
        let mut walk = Walk::new();
        let mut slices = Vec::new();
        let tick = walk.step(|| false, || false, query(&space), |at, len| slices.push((at, len)));
        assert!(tick.wrapped);
        assert_eq!(walk.cursor, 0);
        assert_eq!(tick.unlocked, 18 * MIB);
        assert_eq!(
            slices,
            [(64 * MIB, 4 * MIB), (68 * MIB, 4 * MIB), (72 * MIB, 2 * MIB), (80 * MIB, 4 * MIB), (84 * MIB, 4 * MIB)]
        );
        assert!(slices.iter().all(|&(_, len)| len <= SLICE_BYTES));
    }

    #[test]
    fn an_expired_budget_resumes_mid_view_at_the_next_poke() {
        let space = space();
        let mut walk = Walk::new();
        let mut slices = Vec::new();
        let mut checks = 0;
        let tick = walk.step(
            || {
                checks += 1;
                checks > 3
            },
            || false,
            query(&space),
            |at, len| slices.push((at, len)),
        );
        assert!(!tick.wrapped);
        assert_eq!(slices, [(64 * MIB, 4 * MIB)]);
        assert_eq!(walk.cursor, 68 * MIB);
        let tick = walk.step(|| false, || false, query(&space), |at, len| slices.push((at, len)));
        assert!(tick.wrapped);
        assert_eq!(slices[1], (68 * MIB, 4 * MIB));
        assert_eq!(slices.iter().map(|s| s.1).sum::<usize>(), 18 * MIB);
    }

    #[test]
    fn busy_pipelines_stop_the_walk_before_any_unlock() {
        let space = space();
        let mut walk = Walk::new();
        let tick = walk.step(|| false, || true, query(&space), |_, _| panic!("unlocked while pipelines are made"));
        assert_eq!(tick, Tick::default());
        assert_eq!(walk.cursor, 0);
    }

    #[test]
    fn passes_are_spaced_unless_memory_is_short() {
        let mut walk = Walk::new();
        let now = Instant::now();
        assert!(walk.due(now, || false));
        walk.pass_done = Some(now);
        assert!(!walk.due(now, || false));
        assert!(walk.due(now, || true));
        assert!(walk.due(now + PASS_INTERVAL, || false));
        walk.cursor = 64 * MIB;
        assert!(walk.due(now, || false));
    }

    #[test]
    fn acute_pressure_step_uses_larger_unlock_slices() {
        let space = vec![Region { base: 0, end: 32 * MIB, trim: true }];
        let mut walk = Walk::new();
        let mut slices = Vec::new();
        let tick = walk.step_with_slice(
            PRESSURE_SLICE_BYTES,
            || false,
            || false,
            query(&space),
            |at, len| slices.push((at, len)),
        );
        assert!(tick.wrapped);
        assert_eq!(slices, [(0, 16 * MIB), (16 * MIB, 16 * MIB)]);
    }
}
