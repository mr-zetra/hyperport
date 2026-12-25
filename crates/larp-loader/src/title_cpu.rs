//! Retail build `1.0.2.1` CPU hot-path optimizations (installed before title
//! execution; every site verifies exact machine-code bytes before patching):
//!
//! 1. `spin` (`LARP_TITLE_SPIN`, default on):
//!    - Recursive lock (`+0x4b8a`): test-and-test-and-set read before `lock cmpxchg`,
//!      inline `pause`, 1024-iteration cap to stop cross-core cache-line bouncing.
//!    - Job queue pop (`+0x4d9da60`): inserts `pause` on busy retries.
//!    - Frame heap allocator (`+0x31e30`): bitmask power-of-two / `0x30` alignment
//!      fast-path instead of four 64-bit `div` instructions per allocation.
//!    - Streaming bit setter (`+0x4d9edf0`): read-before-`lock or` + `mfence`.
//!    - Upload shift (`+0x4d9f2c9`, `LARP_TITLE_DIV`): bit shift & mask for `/ 4`.
//! 2. `cas` (`LARP_TITLE_CAS_ADD`, default on): rewrites all 44 `lock cmpxchg` loops
//!    on the graphics context counter into single `lock xadd` instructions.
//! 3. `queue_put` (`LARP_QUEUE_PUT_YIELD`, default on): backs off contended queue-put
//!    waits (`+0x2426c3`) from pause spin -> yield -> `WaitOnAddress` (`WakeByAddressAll`).

const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

fn switch_on(name: &str) -> bool {
    !std::env::var(name)
        .ok()
        .map(|v| v.trim().to_ascii_lowercase())
        .is_some_and(|v| matches!(v.as_str(), "0" | "off" | "false" | "no"))
}

/// # Safety
/// Caller guarantees `base` points to the mapped retail `1.0.2.1` executable image.
unsafe fn holds(base: usize, rva: usize, expected: &[u8]) -> bool {
    // SAFETY: mapped image checked by build hash before calling.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, expected.len()) == expected }
}

/// Installs byte-verified CPU contention and ALU optimizations for supported builds.
/// Call on the main startup path after mapping the image and before spawning title execution.
pub fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(RETAIL_BUILD) {
        return;
    }
    spin::install(base);
    cas::install(base);
    queue_put::install(base);
}

mod spin {
    use super::holds;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const SWITCH: &str = "LARP_TITLE_SPIN";
    const LOCK_SPIN_MOST: u32 = 1024;
    const LOCK_FREE: u64 = 0xFFFF_FFFF_0000_0000;

    const LOCK_SPIN_AT: usize = 0x4B8A;
    const LOCK_SPIN: [u8; 33] = [
        0x85, 0xED, 0x74, 0x1D, 0x49, 0xBE, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x4C, 0x89,
        0xF0, 0xF0, 0x4C, 0x0F, 0xB1, 0x3E, 0x74, 0x3D, 0xE8, 0x79, 0x6A, 0xF4, 0x04, 0xFF, 0xCD, 0x75,
        0xED,
    ];
    const LOCK_SLOW: usize = 0x4BAB;
    const LOCK_SLOW_BYTES: [u8; 13] = [
        0x49, 0xBE, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x4C, 0x39, 0xF3,
    ];
    const LOCK_ACQUIRED: usize = 0x4BDF;
    const LOCK_ACQUIRED_BYTES: [u8; 7] = [0xC7, 0x46, 0x10, 0x01, 0x00, 0x00, 0x00];
    const PAUSE_LEAF: usize = 0x4F4_B620;
    const PAUSE_LEAF_BYTES: [u8; 3] = [0xF3, 0x90, 0xC3];

    const POP_AT: usize = 0x4D9_DA60;
    const POP: [u8; 80] = [
        0x8B, 0x41, 0x04, 0x41, 0x89, 0xC0, 0x89, 0xC2, 0x41, 0x81, 0xE0, 0xFF, 0x07, 0x00, 0x00, 0x8D,
        0x42, 0x01, 0x46, 0x8B, 0x4C, 0x81, 0x08, 0x41, 0x39, 0xC1, 0x75, 0x20, 0x89, 0xD0, 0xF0, 0x44,
        0x0F, 0xB1, 0x49, 0x04, 0x39, 0xC2, 0x75, 0xDB, 0x4A, 0x8B, 0x84, 0xC1, 0x08, 0x20, 0x00, 0x00,
        0x81, 0xC2, 0x00, 0x08, 0x00, 0x00, 0x42, 0x89, 0x54, 0x81, 0x08, 0xC3, 0x79, 0xC2, 0x31, 0xC0,
        0xC3, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC,
    ];
    const POP_PAUSED: [u8; 80] = [
        0x8B, 0x41, 0x04, 0x41, 0x89, 0xC0, 0x89, 0xC2, 0x41, 0x81, 0xE0, 0xFF, 0x07, 0x00, 0x00, 0x8D,
        0x42, 0x01, 0x46, 0x8B, 0x4C, 0x81, 0x08, 0x41, 0x39, 0xC1, 0x75, 0x20, 0x89, 0xD0, 0xF0, 0x44,
        0x0F, 0xB1, 0x49, 0x04, 0x39, 0xC2, 0x75, 0x1A, 0x4A, 0x8B, 0x84, 0xC1, 0x08, 0x20, 0x00, 0x00,
        0x81, 0xC2, 0x00, 0x08, 0x00, 0x00, 0x42, 0x89, 0x54, 0x81, 0x08, 0xC3, 0x78, 0x08, 0xF3, 0x90,
        0xEB, 0xBE, 0xF3, 0x90, 0xEB, 0xBD, 0x31, 0xC0, 0xC3, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC,
    ];

    const HEAP_AT: usize = 0x3_1E30;
    const HEAP_ENTRY: [u8; 16] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x38,
    ];
    const HEAP_LEAS: [(usize, [u8; 7], usize); 5] = [
        (0x3_1E45, [0x48, 0x8D, 0x15, 0x74, 0x67, 0x1D, 0x06], 0x620_85C0),
        (0x3_1EB2, [0x48, 0x8D, 0x0D, 0xE7, 0xC3, 0x77, 0x07], 0x77A_E2A0),
        (0x3_1EB9, [0x48, 0x8D, 0x35, 0x50, 0xC4, 0x77, 0x07], 0x77A_E310),
        (0x3_1ECE, [0x48, 0x8D, 0x0D, 0xFB, 0xC2, 0x77, 0x07], 0x77A_E1D0),
        (0x3_1EE0, [0x48, 0x8D, 0x05, 0x59, 0xC4, 0x77, 0x07], 0x77A_E340),
    ];
    const HEAP_BUFFER_STRIDE: usize = 0x18;
    const HEAP_REVERSE_AT: usize = 0x3_1F13;
    const HEAP_REVERSE: [u8; 17] = [
        0x83, 0xE1, 0x80, 0xE8, 0xE5, 0xEC, 0x57, 0x05, 0x49, 0x89, 0xC7, 0x45, 0x39, 0xFE, 0x0F, 0x8E, 0x80,
    ];
    const HEAP_FORWARD_AT: usize = 0x3_1FE8;
    const HEAP_FORWARD: [u8; 19] = [
        0xE8, 0xA3, 0xE8, 0x57, 0x05, 0x49, 0x89, 0xC7, 0x44, 0x89, 0xFE, 0x03, 0x74, 0x24, 0x20, 0x39, 0xEE,
        0x0F, 0x8E,
    ];

    const BIT_AT: usize = 0x4D9_EDF0;
    const BIT: [u8; 96] = [
        0x81, 0xE2, 0xFF, 0xFF, 0xFF, 0x0F, 0x81, 0xFA, 0xFF, 0xFF, 0xFF, 0x0F, 0x74, 0x3C, 0x89, 0xD0,
        0x48, 0x69, 0xC0, 0xCD, 0x49, 0x49, 0x10, 0x49, 0x89, 0xC0, 0x48, 0xC1, 0xE8, 0x2A, 0x49, 0xC1,
        0xE8, 0x25, 0x45, 0x69, 0xC8, 0xF7, 0x01, 0x00, 0x00, 0x44, 0x29, 0xCA, 0x41, 0xB9, 0x01, 0x00,
        0x00, 0x00, 0x48, 0x8D, 0x14, 0x92, 0xC4, 0x42, 0x39, 0xF7, 0xC1, 0x48, 0xC1, 0xE2, 0x05, 0x48,
        0x8B, 0x4C, 0x11, 0x58, 0xF0, 0x44, 0x09, 0x04, 0x81, 0xC3, 0x48, 0x8B, 0x81, 0x78, 0x76, 0x00,
        0x00, 0xF0, 0x81, 0x88, 0x48, 0x49, 0x10, 0x00, 0x00, 0x40, 0x00, 0x00, 0xC3, 0xCC, 0xCC, 0xCC,
    ];
    const BIT_TESTED: [u8; 96] = [
        0x81, 0xE2, 0xFF, 0xFF, 0xFF, 0x0F, 0x81, 0xFA, 0xFF, 0xFF, 0xFF, 0x0F, 0x74, 0x3F, 0x48, 0x69,
        0xC2, 0xCD, 0x49, 0x49, 0x10, 0x49, 0x89, 0xC0, 0x48, 0xC1, 0xE8, 0x2A, 0x49, 0xC1, 0xE8, 0x25,
        0x45, 0x69, 0xC8, 0xF7, 0x01, 0x00, 0x00, 0x44, 0x29, 0xCA, 0x45, 0x31, 0xC9, 0x45, 0x0F, 0xAB,
        0xC1, 0x48, 0x8D, 0x14, 0x92, 0x48, 0xC1, 0xE2, 0x05, 0x48, 0x8B, 0x4C, 0x11, 0x58, 0x44, 0x85,
        0x0C, 0x81, 0x75, 0x05, 0xF0, 0x44, 0x09, 0x0C, 0x81, 0x0F, 0xAE, 0xF0, 0xC3, 0x48, 0x8B, 0x81,
        0x78, 0x76, 0x00, 0x00, 0xF0, 0x81, 0x88, 0x48, 0x49, 0x10, 0x00, 0x00, 0x40, 0x00, 0x00, 0xC3,
    ];

    fn rel32(op: u8, at: usize, to: usize) -> [u8; 5] {
        let d = i32::try_from(to as i64 - (at as i64 + 5)).expect("within a 32-bit jump");
        let mut b = [op; 5];
        b[1..].copy_from_slice(&d.to_le_bytes());
        b
    }

    fn lock_stub(at: usize, slow: usize, acquired: usize) -> Vec<u8> {
        let mut c = Vec::with_capacity(96);
        c.extend([0x85, 0xED, 0x74, 0x00]); // test ebp, ebp; jz exhausted
        let to_exhausted = c.len() - 1;
        c.push(0xB8); // mov eax, LOCK_SPIN_MOST
        c.extend(LOCK_SPIN_MOST.to_le_bytes());
        c.extend([0x39, 0xC5, 0x0F, 0x47, 0xE8]); // cmp ebp, eax; cmova ebp, eax
        c.extend([0x49, 0xBE]); // mov r14, LOCK_FREE
        c.extend(LOCK_FREE.to_le_bytes());
        let spin = c.len();
        c.extend([0x48, 0x8B, 0x06]); // mov rax, [rsi]
        c.extend([0x4C, 0x39, 0xF0, 0x75, 0x07]); // cmp rax, r14; jne turn
        c.extend([0xF0, 0x4C, 0x0F, 0xB1, 0x3E]); // lock cmpxchg [rsi], r15
        c.extend([0x74, 0x00]); // je acquired
        let to_acquired = c.len() - 1;
        c.extend([0xF3, 0x90, 0xFF, 0xCD, 0x75]); // pause; dec ebp; jnz spin
        c.push((spin as isize - (c.len() as isize + 1)) as i8 as u8);
        let exhausted = c.len();
        c.extend(rel32(0xE9, at + c.len(), slow));
        let acquired_off = c.len();
        c.extend(rel32(0xE9, at + c.len(), acquired));
        c[to_exhausted] = u8::try_from(exhausted - (to_exhausted + 1)).expect("short");
        c[to_acquired] = u8::try_from(acquired_off - (to_acquired + 1)).expect("short");
        c
    }

    mod div {
        use super::holds;
        const DIV_SWITCH: &str = "LARP_TITLE_DIV";
        const AT: usize = 0x4D9_F2C9;
        const TITLE: [u8; 50] = [
            0xE8, 0xF2, 0x00, 0x00, 0x00, 0x89, 0xC1, 0x49, 0xB8, 0x27, 0x00, 0x00, 0x00, 0x01, 0x00,
            0x00, 0x00, 0x4C, 0x89, 0xF0, 0x31, 0xD2, 0xC1, 0xE9, 0x03, 0x4C, 0x89, 0x44, 0x24, 0x20,
            0xC7, 0x44, 0x24, 0x28, 0x88, 0x16, 0x00, 0x00, 0x48, 0xC7, 0x44, 0x24, 0x30, 0x00, 0x00,
            0x00, 0x00, 0x48, 0xF7, 0xF1,
        ];
        const OURS: [u8; 50] = [
            0x44, 0x89, 0xF2, 0x83, 0xE2, 0x03, 0x90, 0x49, 0xB8, 0x27, 0x00, 0x00, 0x00, 0x01, 0x00,
            0x00, 0x00, 0x4C, 0x89, 0xF0, 0x48, 0xC1, 0xE8, 0x02, 0x90, 0x4C, 0x89, 0x44, 0x24, 0x20,
            0xC7, 0x44, 0x24, 0x28, 0x88, 0x16, 0x00, 0x00, 0x48, 0xC7, 0x44, 0x24, 0x30, 0x00, 0x00,
            0x00, 0x00, 0x0F, 0x1F, 0x00,
        ];
        const ARGUMENT_AT: usize = 0x4D9_F28E;
        const ARGUMENT: [u8; 2] = [0xB1, 0x27];
        const LEAF_AT: usize = 0x4D9_F3C0;
        const LEAF: [u8; 23] = [
            0x84, 0xC9, 0x7E, 0x10, 0xFE, 0xC9, 0x48, 0x8D, 0x15, 0xEB, 0xE1, 0x44, 0x01, 0x0F, 0xB6,
            0xC1, 0x8B, 0x04, 0x82, 0xC3, 0x31, 0xC0, 0xC3,
        ];
        const ENTRY_AT: usize = 0x61E_D5B8 + 0x26 * 4;
        const ENTRY: u32 = 32;
        const AFTER_AT: usize = 0x4D9_F2FB;
        const AFTER: [u8; 29] = [
            0x48, 0xB9, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x89, 0x44, 0x24, 0x38, 0x48,
            0x8B, 0x05, 0xB0, 0xE7, 0x07, 0x05, 0x48, 0x89, 0x4C, 0x24, 0x3C, 0x48, 0x39, 0xD8,
        ];

        pub(super) fn install(base: usize) {
            if !super::super::switch_on(DIV_SWITCH) {
                return;
            }
            // SAFETY: mapped build 1.0.2.1 image; every surrounding block verified before patching.
            let res: Result<(), String> = unsafe {
                for (rva, bytes) in [(ARGUMENT_AT, &ARGUMENT[..]), (LEAF_AT, &LEAF[..]), (AFTER_AT, &AFTER[..])] {
                    if !holds(base, rva, bytes) {
                        tracing::warn!("title cpu: div-by-4 skipped (mismatch at title+{rva:#x})");
                        return;
                    }
                }
                let entry = ((base + ENTRY_AT) as *const u32).read_unaligned();
                if entry != ENTRY {
                    tracing::warn!("title cpu: div-by-4 divisor entry mismatch ({entry})");
                    return;
                }
                crate::detour::patch(base + AT, &TITLE, &OURS).map_err(|e| e.to_string())
            };
            match res {
                Ok(()) => tracing::info!("title cpu: replaced upload divide-by-4 with shift ({DIV_SWITCH})"),
                Err(e) => tracing::warn!("title cpu: div-by-4 not patched: {e}"),
            }
        }
    }

    mod heap {
        use super::*;
        use std::sync::atomic::AtomicU64;

        pub(super) static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
        pub(super) static TABLES: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];
        type Alloc = extern "win64" fn(u64, u64, u64, u64, u64) -> u64;

        fn gcd(mut a: u64, mut b: u64) -> u64 {
            if a == 0 || b == 0 {
                return a | b;
            }
            let twos = (a | b).trailing_zeros();
            a >>= a.trailing_zeros();
            loop {
                b >>= b.trailing_zeros();
                if a > b {
                    std::mem::swap(&mut a, &mut b);
                }
                b -= a;
                if b == 0 {
                    return a << twos;
                }
            }
        }

        fn multiple(class: u64, asked: u64) -> Option<u64> {
            if class == 0 || asked == 0 {
                return None;
            }
            if class.is_power_of_two()
                && asked.is_power_of_two()
                && class.trailing_zeros() + asked.trailing_zeros() < 64
            {
                return Some(class.max(asked));
            }
            if class == 0x30 && asked.is_power_of_two() && asked <= (1 << 57) {
                return Some(if asked <= 0x10 { 0x30 } else { asked * 3 });
            }
            let m = class.wrapping_mul(asked) / gcd(class, asked);
            (m != 0).then_some(m)
        }

        fn rem(x: u64, align: u64) -> u64 {
            if align.is_power_of_two() { x & (align - 1) } else { x % align }
        }

        fn align_up(off: u64, delta: u64, align: u64) -> u64 {
            let at = delta.wrapping_add(off);
            if rem(at, align) == 0 {
                return off;
            }
            align
                .wrapping_add(off)
                .wrapping_sub(1)
                .wrapping_sub(rem(align.wrapping_add(at).wrapping_sub(1), align))
        }

        fn align_down(off: u64, delta: u64, align: u64) -> u64 {
            off.wrapping_sub(rem(delta.wrapping_add(off), align))
        }

        fn bump(state: &AtomicU64, size: u32, reverse: bool, delta: u64, align: u64) -> Option<u32> {
            const MOST: u32 = i32::MAX as u32;
            if size > MOST || align == 0 || align > u64::from(MOST) {
                return None;
            }
            let mut seen = state.load(Ordering::Relaxed);
            loop {
                let (low, high) = (seen as u32, (seen >> 32) as u32);
                if low > MOST || high > MOST || low > high {
                    return None;
                }
                let (placed, next) = if reverse {
                    let top = high.checked_sub(size)? & 0xFFFF_FF80;
                    let aligned = align_down(u64::from(top), delta, align);
                    if aligned > u64::from(top) {
                        return None;
                    }
                    let placed = u32::try_from(aligned).ok()?;
                    if placed < low {
                        return None;
                    }
                    (placed, u64::from(low) | (u64::from(placed) << 32))
                } else {
                    let aligned = align_up(u64::from(low), delta, align);
                    if aligned < u64::from(low) {
                        return None;
                    }
                    let placed = u32::try_from(aligned).ok()?;
                    let end = placed.checked_add(size)?;
                    if end > MOST || end > high {
                        return None;
                    }
                    (placed, u64::from(end) | (u64::from(high) << 32))
                };
                match state.compare_exchange(seen, next, Ordering::AcqRel, Ordering::Relaxed) {
                    Ok(_) => return Some(placed),
                    Err(now) => {
                        std::hint::spin_loop();
                        seen = now;
                    }
                }
            }
        }

        #[cold]
        #[inline(never)]
        fn title(size: u64, reverse: u64, class: u64, align: u64, heap: u64) -> u64 {
            // SAFETY: stored before hook activation with identical signature.
            let original = unsafe { std::mem::transmute::<usize, Alloc>(ORIGINAL.load(Ordering::Acquire)) };
            original(size, reverse, class, align, heap)
        }

        pub(super) extern "win64" fn alloc(size: u64, reverse: u64, class: u64, align: u64, heap: u64) -> u64 {
            let [aligns, biases, bases, buffers, states] = TABLES.each_ref().map(|t| t.load(Ordering::Relaxed));
            // SAFETY: pointers derived from verified LEA targets inside build 1.0.2.1.
            let class_align = unsafe { *((aligns + (class as u32 as usize) * 8) as *const u64) };
            let Some(m) = multiple(class_align, align) else {
                return title(size, reverse, class, align, heap);
            };
            let at = heap as u32 as usize;
            // SAFETY: title per-heap arrays checked at install; state word modified atomically.
            let (delta, heap_base, state) = unsafe {
                let bias = u64::from(*((biases + at * 4) as *const u32));
                let heap_base = *((bases + at * 8) as *const u64);
                let buffer = *((buffers + at * HEAP_BUFFER_STRIDE) as *const u64);
                (
                    bias.wrapping_add(heap_base).wrapping_sub(buffer),
                    heap_base,
                    AtomicU64::from_ptr((states + at * 8) as *mut u64),
                )
            };
            match bump(state, size as u32, reverse as u8 != 0, delta, m) {
                Some(placed) => u64::from(placed).wrapping_add(heap_base),
                None => title(size, reverse, class, align, heap),
            }
        }
    }

    pub(super) fn install(base: usize) {
        div::install(base);
        if !super::switch_on(SWITCH) {
            return;
        }
        let mut applied = Vec::new();
        // SAFETY: mapped image verified against RETAIL_BUILD before title execution.
        unsafe {
            if [
                (LOCK_SPIN_AT, &LOCK_SPIN[..]),
                (LOCK_SLOW, &LOCK_SLOW_BYTES[..]),
                (LOCK_ACQUIRED, &LOCK_ACQUIRED_BYTES[..]),
                (PAUSE_LEAF, &PAUSE_LEAF_BYTES[..]),
            ]
            .into_iter()
            .all(|(rva, b)| holds(base, rva, b))
            {
                if crate::detour::jump_stub(base + LOCK_SPIN_AT, &LOCK_SPIN, |at| {
                    lock_stub(at, base + LOCK_SLOW, base + LOCK_ACQUIRED)
                })
                .is_ok()
                {
                    applied.push("lock");
                }
            }
            if crate::detour::patch(base + POP_AT, &POP, &POP_PAUSED).is_ok() {
                applied.push("pop");
            }
            if crate::detour::patch(base + BIT_AT, &BIT, &BIT_TESTED).is_ok() {
                applied.push("bit");
            }
            if holds(base, HEAP_AT, &HEAP_ENTRY)
                && holds(base, HEAP_REVERSE_AT, &HEAP_REVERSE)
                && holds(base, HEAP_FORWARD_AT, &HEAP_FORWARD)
                && HEAP_LEAS.iter().all(|(rva, lea, _)| holds(base, *rva, lea))
            {
                for (slot, (_, _, table)) in heap::TABLES.iter().zip(&HEAP_LEAS) {
                    slot.store(base + table, Ordering::Relaxed);
                }
                if crate::detour::detour(base + HEAP_AT, &HEAP_ENTRY, &[], heap::alloc as *const () as usize, &heap::ORIGINAL).is_ok() {
                    applied.push("heap");
                }
            }
        }
        if !applied.is_empty() {
            tracing::info!(parts = ?applied, "title cpu: contention and allocator optimizations installed ({SWITCH})");
        }
    }
}

mod cas {
    use super::holds;
    use iced_x86::{Code, Decoder, DecoderOptions, Instruction, Mnemonic, Register};

    const SWITCH: &str = "LARP_TITLE_CAS_ADD";
    const STEP: i64 = 0x0400_0000;

    pub(super) const SITES: [(usize, &[u8]); 44] = [
        (0x56AB7, &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x56ADD, &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x93321, &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x943C4, &[0x41, 0x8B, 0x0F, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x07, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x943E8, &[0x41, 0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0xBFB40, &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0xBFB64, &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0xBFC3D, &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0xBFC61, &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0xBFD14, &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0xBFD38, &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x139B59, &[0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x13E39D, &[0x41, 0x8B, 0x0C, 0x24, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x04, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEB]),
        (0x13E3C3, &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x1406AE, &[0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x2747E2, &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x274808, &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x248CB24, &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248CB4C, &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248CC74, &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248CC9C, &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248CD74, &[0x41, 0x8B, 0x0E, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x06, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248CD98, &[0x41, 0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x248CE92, &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x248CEB8, &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x248D08F, &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248D0B7, &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248D238, &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248D260, &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248D3DF, &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248D407, &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248D588, &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x248D5B0, &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x2490E44, &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x2490E9D, &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x24921C7, &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x24921DD, &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x325B220, &[0x8B, 0x0E, 0x48, 0x8D, 0xBB, 0xA8, 0x12, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE]),
        (0x4E33E94, &[0x41, 0x8B, 0x4D, 0x00, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x4E33EC4, &[0x41, 0x8B, 0x4D, 0x00, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x555E6A1, &[0x41, 0x8B, 0x0E, 0x66, 0x66, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x555E6D3, &[0x41, 0x8B, 0x0E, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED]),
        (0x555E87D, &[0x41, 0x8B, 0x0C, 0x24, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
        (0x555E8B4, &[0x41, 0x8B, 0x0C, 0x24, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC]),
    ];

    const NOPS: [&[u8]; 10] = [
        &[],
        &[0x90],
        &[0x66, 0x90],
        &[0x0F, 0x1F, 0x00],
        &[0x0F, 0x1F, 0x40, 0x00],
        &[0x0F, 0x1F, 0x44, 0x00, 0x00],
        &[0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
        &[0x0F, 0x1F, 0x80, 0x00, 0x00, 0x00, 0x00],
        &[0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
    ];

    fn nops(mut len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        while len > 0 {
            let n = len.min(9);
            out.extend_from_slice(NOPS[n]);
            len -= n;
        }
        out
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Word {
        base: Register,
        displacement: u64,
    }

    fn word_of(i: &Instruction) -> Option<Word> {
        let plain = i.memory_index() == Register::None
            && !i.is_ip_rel_memory_operand()
            && i.memory_base().is_gpr64();
        plain.then(|| Word {
            base: i.memory_base(),
            displacement: i.memory_displacement64(),
        })
    }

    fn xadd_from(cmpxchg: &[u8]) -> Option<Vec<u8>> {
        let at = cmpxchg.windows(2).position(|w| w == [0x0F, 0xB1])?;
        let (prefixes, rest) = cmpxchg.split_at(at);
        let mut out = Vec::with_capacity(cmpxchg.len());
        match prefixes {
            [0xF0] => out.push(0xF0),
            [0xF0, rex @ 0x40..=0x4F] => {
                out.push(0xF0);
                let rex = rex & !0x04;
                if rex != 0x40 {
                    out.push(rex);
                }
            }
            _ => return None,
        }
        let modrm = *rest.get(2)?;
        out.extend_from_slice(&[0x0F, 0xC1, modrm & 0xC7]);
        out.extend_from_slice(&rest[3..]);
        Some(out)
    }

    fn bytes_of<'a>(old: &'a [u8], at: usize, i: &Instruction) -> &'a [u8] {
        &old[(i.ip() as usize - at)..(i.next_ip() as usize - at)]
    }

    pub(super) fn rewrite(at: usize, old: &[u8]) -> Result<Vec<u8>, String> {
        let all: Vec<Instruction> =
            Decoder::with_ip(64, old, at as u64, DecoderOptions::NONE).into_iter().collect();
        if all.iter().any(Instruction::is_invalid)
            || all.iter().map(Instruction::len).sum::<usize>() != old.len()
            || all.len() < 6
        {
            return Err("not whole instructions".into());
        }
        let (before, core) = all.split_at(all.len() - 6);
        let [lea, copy, cmpxchg, cmp, keep, jne] = core else { unreachable!() };
        let bytes = |i: &Instruction| bytes_of(old, at, i);
        let own = lea.op0_register();
        let step = lea.memory_displacement64() as i64;
        let lea_ok = lea.code() == Code::Lea_r32_m
            && lea.memory_base() == Register::RCX
            && lea.memory_index() == Register::None
            && (step == STEP || step == -STEP);
        if !lea_ok || own == Register::EAX || own == Register::ECX {
            return Err("the loop's lea".into());
        }
        let is = |i: &Instruction, codes: &[Code], a: Register, b: Register| {
            codes.contains(&i.code()) && i.op0_register() == a && i.op1_register() == b
        };
        if !is(copy, &[Code::Mov_r32_rm32, Code::Mov_rm32_r32], Register::EAX, Register::ECX) {
            return Err("the loop's mov eax, ecx".into());
        }
        let word = word_of(cmpxchg).ok_or("the loop's exchanged word")?;
        let clash = |r: Register| [Register::RAX, Register::RCX, own.full_register()].contains(&r.full_register());
        if cmpxchg.code() != Code::Cmpxchg_rm32_r32
            || !cmpxchg.has_lock_prefix()
            || cmpxchg.op1_register() != own
            || clash(word.base)
        {
            return Err("the loop's lock cmpxchg".into());
        }
        if !is(cmp, &[Code::Cmp_rm32_r32], Register::ECX, Register::EAX)
            || !is(keep, &[Code::Mov_rm32_r32, Code::Mov_r32_rm32], Register::ECX, Register::EAX)
        {
            return Err("the loop's cmp/mov".into());
        }
        if !matches!(jne.code(), Code::Jne_rel8_64 | Code::Jne_rel32_64) || jne.near_branch_target() != lea.ip() {
            return Err("the loop's jne".into());
        }
        let mut new = Vec::with_capacity(old.len());
        let mut read = false;
        for i in before {
            if i.mnemonic() == Mnemonic::Nop {
                continue;
            }
            if i.code() == Code::Mov_r32_rm32 && i.op0_register() == Register::ECX && word_of(i) == Some(word) && !read {
                read = true;
                continue;
            }
            let other = i.code() == Code::Lea_r64_m
                && i.memory_index() == Register::None
                && !i.is_ip_rel_memory_operand()
                && !clash(i.op0_register())
                && i.op0_register() != word.base
                && !clash(i.memory_base());
            if !other {
                return Err(format!("{:#x} before the loop", i.ip()));
            }
            new.extend_from_slice(bytes(i));
        }
        new.push(0xB8);
        new.extend_from_slice(&(step as i32).to_le_bytes());
        new.extend(xadd_from(bytes(cmpxchg)).ok_or("lock cmpxchg bytes")?);
        new.extend_from_slice(&[0x89, 0xC1]);
        new.extend_from_slice(bytes(lea));
        new.extend_from_slice(&[0x39, 0xC1]);
        let room = old.len().checked_sub(new.len()).ok_or("no room")?;
        new.extend(nops(room));
        let made: Vec<Instruction> =
            Decoder::with_ip(64, &new, at as u64, DecoderOptions::NONE).into_iter().collect();
        let xadd = made.iter().find(|i| i.mnemonic() == Mnemonic::Xadd).ok_or("no xadd made")?;
        let sound = xadd.code() == Code::Xadd_rm32_r32
            && xadd.has_lock_prefix()
            && xadd.op1_register() == Register::EAX
            && word_of(xadd) == Some(word)
            && made.iter().all(|i| !i.is_invalid() && !matches!(i.mnemonic(), Mnemonic::Jne | Mnemonic::Jmp | Mnemonic::Call))
            && made.iter().map(Instruction::len).sum::<usize>() == old.len();
        if !sound {
            return Err("invalid generated code".into());
        }
        Ok(new)
    }

    pub(super) fn install(base: usize) {
        if !super::switch_on(SWITCH) {
            return;
        }
        let mut made = Vec::with_capacity(SITES.len());
        for &(rva, old) in &SITES {
            // SAFETY: mapped image verified against RETAIL_BUILD before execution.
            if !unsafe { holds(base, rva, old) } {
                tracing::warn!("title cpu: cas xadd skipped (mismatch at title+{rva:#x})");
                return;
            }
            match rewrite(base + rva, old) {
                Ok(n) => made.push(n),
                Err(e) => {
                    tracing::warn!("title cpu: cas xadd decode failed at title+{rva:#x}: {e}");
                    return;
                }
            }
        }
        for (n, (&(rva, old), new)) in SITES.iter().zip(&made).enumerate() {
            // SAFETY: verified whole instructions; rollback all on failure.
            if let Err(e) = unsafe { crate::detour::patch(base + rva, old, new) } {
                for (&(rva, old), new) in SITES.iter().zip(&made).take(n) {
                    // SAFETY: rolling back partial write.
                    let _ = unsafe { crate::detour::patch(base + rva, new, old) };
                }
                tracing::warn!("title cpu: cas xadd write failed at title+{rva:#x}: {e}");
                return;
            }
        }
        tracing::info!(sites = made.len(), "title cpu: rewrote CAS counter loops to single lock xadd ({SWITCH})");
    }
}

mod queue_put {
    use super::holds;
    use std::sync::atomic::{AtomicU16, AtomicU32, Ordering};
    use windows_sys::Win32::System::Threading::{WaitOnAddress, WakeByAddressAll};

    const SWITCH: &str = "LARP_QUEUE_PUT_YIELD";
    const PUT: usize = 0x24_25D0;
    const PUT_ENTRY: [u8; 10] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20];
    const WAIT: usize = 0x24_26C3;
    const WAIT_BYTES: [u8; 10] = [0x89, 0xF8, 0x66, 0xF0, 0x0F, 0xB1, 0x56, 0x14, 0x75, 0xF6];
    const EPILOGUE: [u8; 11] = [0x48, 0x83, 0xC4, 0x20, 0x5B, 0x5D, 0x5F, 0x5E, 0x41, 0x5E, 0xC3];
    const FULL_TEST: usize = 0x24_26B9;
    const FULL_TEST_BYTES: [u8; 10] = [0x0F, 0xB7, 0x46, 0x10, 0x66, 0x39, 0xD0, 0x75, 0x01, 0xCC];
    const SPINS: u32 = 64;
    const YIELDS: u32 = 16;
    const BED_MS: u32 = 2;

    #[repr(align(64))]
    struct Bed {
        call: AtomicU32,
        in_it: AtomicU32,
    }

    struct Beds([Bed; 256]);
    static BEDS: Beds = Beds([const { Bed { call: AtomicU32::new(0), in_it: AtomicU32::new(0) } }; 256]);

    impl Beds {
        fn of(&self, counter: usize, place: u16) -> &Bed {
            let queue = (counter >> 4) ^ (counter >> 12);
            &self.0[queue.wrapping_add(usize::from(place)) % self.0.len()]
        }

        fn sleep(&self, counter: &AtomicU16, mine: u16, most: u32) {
            let bed = self.of(counter.as_ptr() as usize, mine);
            bed.in_it.fetch_add(1, Ordering::SeqCst);
            let call = bed.call.load(Ordering::SeqCst);
            if counter.load(Ordering::SeqCst) != mine {
                // SAFETY: live 4-byte aligned counter within static table.
                unsafe { WaitOnAddress(bed.call.as_ptr().cast(), (&raw const call).cast(), size_of::<u32>(), most) };
            }
            bed.in_it.fetch_sub(1, Ordering::SeqCst);
        }

        fn wake(&self, counter: &AtomicU16, place: u16) {
            let bed = self.of(counter.as_ptr() as usize, place);
            if bed.in_it.load(Ordering::SeqCst) != 0 {
                bed.call.fetch_add(1, Ordering::SeqCst);
                // SAFETY: live static AtomicU32.
                unsafe { WakeByAddressAll(bed.call.as_ptr().cast()) };
            }
        }
    }

    extern "system" fn open_in_turn(counter: usize, mine: u32, next: u32) {
        // SAFETY: title queue's aligned 16-bit sequence counter.
        let counter = unsafe { &*(counter as *const AtomicU16) };
        let (mine, next) = (mine as u16, next as u16);
        let mut turn = 0u32;
        while counter.compare_exchange(mine, next, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            if turn < SPINS {
                std::hint::spin_loop();
            } else if turn < SPINS + YIELDS {
                std::thread::yield_now();
            } else {
                BEDS.sleep(counter, mine, BED_MS);
            }
            turn = turn.saturating_add(1);
        }
        BEDS.wake(counter, next);
    }

    fn stub() -> Vec<u8> {
        let mut s = vec![
            0x44, 0x0F, 0xB7, 0xC2, // movzx r8d, dx
            0x0F, 0xB7, 0xD7, // movzx edx, di
            0x48, 0x8D, 0x4E, 0x14, // lea rcx, [rsi+14h]
            0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
            0x48, 0xB8,
        ];
        s.extend_from_slice(&(open_in_turn as *const () as u64).to_le_bytes());
        s.extend_from_slice(&[
            0xFF, 0xD0, // call rax
            0x48, 0x83, 0xC4, 0x28, // add rsp, 28h
            0x89, 0xF8, // mov eax, edi
            0xC3, // ret
        ]);
        s
    }

    pub(super) fn install(base: usize) {
        if !super::switch_on(SWITCH) {
            return;
        }
        // SAFETY: mapped image verified against RETAIL_BUILD before title starts.
        unsafe {
            for (at, bytes) in [(PUT, &PUT_ENTRY[..]), (FULL_TEST, &FULL_TEST_BYTES[..]), (WAIT + WAIT_BYTES.len(), &EPILOGUE[..])] {
                if !holds(base, at, bytes) {
                    tracing::warn!("title cpu: queue_put skipped (mismatch at title+{at:#x})");
                    return;
                }
            }
            match crate::detour::call_stub(base + WAIT, &WAIT_BYTES, &stub()) {
                Ok(()) => tracing::info!("title cpu: WaitOnAddress queue_put backoff active ({SWITCH})"),
                Err(e) => tracing::warn!("title cpu: queue_put wait not changed: {e}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cas;
    use iced_x86::{Decoder, DecoderOptions, FlowControl};

    #[test]
    fn every_cas_loop_rewrites_to_single_lock_xadd_of_same_length() {
        for &(rva, old) in &super::cas::SITES {
            let new = cas::rewrite(rva, old).unwrap_or_else(|e| panic!("{rva:#x}: {e}"));
            assert_eq!(new.len(), old.len(), "{rva:#x}");
            let made: Vec<_> = Decoder::with_ip(64, &new, rva as u64, DecoderOptions::NONE).into_iter().collect();
            assert_eq!(made.iter().filter(|i| i.has_lock_prefix()).count(), 1, "{rva:#x}");
            assert!(made.iter().all(|i| !i.is_invalid() && i.flow_control() == FlowControl::Next), "{rva:#x}");
        }
    }
}
