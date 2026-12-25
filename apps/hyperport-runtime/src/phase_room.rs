//! Waits for room when pushing onto the title's 128-entry render-phase job ring
//! (`LARP_PHASE_QUEUE_WAIT`, retail build 1.0.2.1), preventing dropped job sentinels
//! and 30-second watchdog hangs when running more recording threads.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_PHASE_QUEUE_WAIT";

const SLOTS: u32 = 128;
const MARKS: [u32; 3] = [96, 112, 120];
const WAIT_MOST: Duration = Duration::from_secs(10);

struct Read {
    at: usize,
    bytes: [u8; 6],
    lock_in_rdi: bool,
    lock_call: [u8; 5],
    lock_set: usize,
}

const READS: [Read; 3] = [
    Read {
        at: 0x43C_3B46,
        bytes: [0x8B, 0x05, 0x04, 0x83, 0x87, 0x05],
        lock_in_rdi: false,
        lock_call: [0xE8, 0xFA, 0x7A, 0xAD, 0x00],
        lock_set: 0x43C_3B3E,
    },
    Read {
        at: 0x43C_3C7C,
        bytes: [0x8B, 0x05, 0xCE, 0x81, 0x87, 0x05],
        lock_in_rdi: false,
        lock_call: [0xE8, 0xC4, 0x79, 0xAD, 0x00],
        lock_set: 0x43C_3C74,
    },
    Read {
        at: 0x43C_3155,
        bytes: [0x8B, 0x05, 0xF5, 0x8C, 0x87, 0x05],
        lock_in_rdi: true,
        lock_call: [0xE8, 0xEB, 0x84, 0xAD, 0x00],
        lock_set: 0x43C_3143,
    },
];

const FULL_TEST: [u8; 7] = [0x3D, 0x80, 0x00, 0x00, 0x00, 0x0F, 0x84];
const COUNT_AT_RVA: usize = 0x09C3_BE50;
const LOCK_RVA: usize = 0x04E9_B640;
const UNLOCK_RVA: usize = 0x04E9_B630;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Off,
    Count,
    Wait,
}

fn mode(word: Option<&str>) -> Mode {
    match word {
        Some(w) if ["0", "off", "false", "no"].iter().any(|o| o.eq_ignore_ascii_case(w)) => Mode::Off,
        Some(w) if w.eq_ignore_ascii_case("count") => Mode::Count,
        _ => Mode::Wait,
    }
}

struct Ring {
    count: usize,
    lock: extern "system" fn(usize) -> usize,
    unlock: extern "system" fn(usize) -> usize,
}

static RING: OnceLock<Ring> = OnceLock::new();
static WAIT: AtomicBool = AtomicBool::new(false);
static PEAK: AtomicU32 = AtomicU32::new(0);
static FULL: AtomicU64 = AtomicU64::new(0);
static FULL_US: AtomicU64 = AtomicU64::new(0);
static LEFT_OUT: AtomicU64 = AtomicU64::new(0);

fn crossed(was: u32, now: u32) -> impl Iterator<Item = u32> {
    MARKS.into_iter().filter(move |&m| was < m && now >= m)
}

fn said(n: u64) -> bool {
    n <= 4 || n.is_power_of_two()
}

fn room_within(
    mut count: impl FnMut() -> u32,
    mut unlock: impl FnMut(),
    mut lock: impl FnMut(),
    mut pause: impl FnMut(u32),
    most: Duration,
) -> u32 {
    let began = Instant::now();
    let mut turn = 0;
    loop {
        let now = count();
        if now < SLOTS || began.elapsed() >= most {
            return now;
        }
        unlock();
        pause(turn);
        lock();
        turn += 1;
    }
}

extern "system" fn room(lock: usize) -> u32 {
    let Some(r) = RING.get() else { return 0 };
    // SAFETY: the title's count u32 read under the lock held by caller.
    let count = || unsafe { (r.count as *const u32).read_volatile() };
    let now = count();
    let was = PEAK.fetch_max(now, Ordering::Relaxed);
    for mark in crossed(was, now) {
        tracing::info!("render phases: job ring reached {mark}/{SLOTS} entries ({now})");
    }
    if now < SLOTS {
        return now;
    }
    if !WAIT.load(Ordering::Relaxed) {
        let n = LEFT_OUT.fetch_add(1, Ordering::Relaxed) + 1;
        if said(n) {
            tracing::warn!(
                "render phases: job ring full ({SLOTS}) at push ({n} times); {SWITCH}=1 waits for room"
            );
        }
        return now;
    }
    let began = Instant::now();
    let after = room_within(
        count,
        || {
            (r.unlock)(lock);
            crate::subrender::flush_pending_wakes();
        },
        || {
            (r.lock)(lock);
        },
        |turn| {
            if turn < 64 {
                std::thread::yield_now();
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        },
        WAIT_MOST,
    );
    let us = began.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    if after >= SLOTS {
        LEFT_OUT.fetch_add(1, Ordering::Relaxed);
        tracing::error!(
            "render phases: job ring stayed full for {:.1} s; falling back to game drop path ({SWITCH})",
            us as f64 / 1e6
        );
        return after;
    }
    let n = FULL.fetch_add(1, Ordering::Relaxed) + 1;
    let all = FULL_US.fetch_add(us, Ordering::Relaxed) + us;
    if said(n) {
        tracing::warn!(
            "render phases: job ring was full ({SLOTS}); waited {:.2} ms for room ({n} times, {:.1} ms total; {SWITCH})",
            us as f64 / 1000.0,
            all as f64 / 1000.0
        );
    }
    after
}

fn stub(lock_in_rdi: bool) -> Vec<u8> {
    let mut s = vec![0x48, 0x83, 0xEC, 0x28];
    s.extend_from_slice(if lock_in_rdi { &[0x48, 0x89, 0xF9] } else { &[0x48, 0x89, 0xD9] });
    s.extend_from_slice(&[0x48, 0xB8]);
    s.extend_from_slice(&(room as *const () as u64).to_le_bytes());
    s.extend_from_slice(&[0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x28, 0xC3]);
    s
}

fn is_the_builds(r: &Read, found: &[u8], set: &[u8]) -> bool {
    let set_ok = set == if r.lock_in_rdi { [0x48, 0x89, 0xF9] } else { [0x48, 0x89, 0xD9] };
    let call_ok = found[..5] == r.lock_call || found[0] == 0xE8;
    set_ok && call_ok && found[5..11] == r.bytes && found[11..] == FULL_TEST
}

/// # Safety
/// `base` must be the mapped retail 1.0.2.1 image before execution begins.
unsafe fn place(base: usize, wait: bool) -> Result<usize, String> {
    for r in &READS {
        // SAFETY: mapped image memory verified by retail hash.
        let found = unsafe { std::slice::from_raw_parts((base + r.at - 5) as *const u8, 5 + 6 + FULL_TEST.len()) };
        // SAFETY: mapped image memory verified by retail hash.
        let set = unsafe { std::slice::from_raw_parts((base + r.lock_set) as *const u8, 3) };
        if !is_the_builds(r, found, set) {
            return Err(format!("the code at title+{:#x} is {found:02x?}, not expected", r.at));
        }
    }
    // SAFETY: verified retail lock/unlock entrypoints.
    let (lock, unlock) = unsafe {
        (
            std::mem::transmute::<usize, extern "system" fn(usize) -> usize>(base + LOCK_RVA),
            std::mem::transmute::<usize, extern "system" fn(usize) -> usize>(base + UNLOCK_RVA),
        )
    };
    if RING.set(Ring { count: base + COUNT_AT_RVA, lock, unlock }).is_err() {
        return Err("placed once already".into());
    }
    WAIT.store(wait, Ordering::Relaxed);
    let mut placed = 0;
    for r in &READS {
        // SAFETY: verified 6-byte instruction boundary patched prior to execution.
        match unsafe { larp_loader::call_stub(base + r.at, &r.bytes, &stub(r.lock_in_rdi)) } {
            Ok(()) => placed += 1,
            Err(e) => tracing::warn!("render phases: read at title+{:#x} unchanged: {e}", r.at),
        }
    }
    Ok(placed)
}

pub fn install(blake3_hex: &str, base: usize) {
    let env_val = std::env::var(SWITCH).ok();
    let mode = mode(env_val.as_deref().map(str::trim));
    if mode == Mode::Off {
        tracing::info!("render phases: job ring wait disabled ({SWITCH}=0)");
        return;
    }
    if blake3_hex != RETAIL_BUILD {
        return;
    }
    // SAFETY: retail image verified before title entry.
    let placed = match unsafe { place(base, mode == Mode::Wait) } {
        Ok(placed) => placed,
        Err(e) => {
            tracing::warn!("render phases: {e}; job ring wait skipped ({SWITCH})");
            return;
        }
    };
    tracing::info!(
        "render phases: job ring room wait active ({placed}/{} hooks, {SLOTS} slots, {SWITCH}={})",
        READS.len(),
        if mode == Mode::Wait { "1" } else { "count" }
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_room_mode_and_wait_behave_cleanly() {
        assert_eq!(mode(None), Mode::Wait);
        assert_eq!(mode(Some("count")), Mode::Count);
        assert_eq!(mode(Some("0")), Mode::Off);
        assert_eq!(mode(Some("off")), Mode::Off);

        use std::cell::Cell;
        let queued = Cell::new(SLOTS);
        let held = Cell::new(true);
        let after = room_within(
            || queued.get(),
            || held.set(false),
            || held.set(true),
            |turn| if turn == 2 { queued.set(SLOTS - 1); },
            Duration::from_secs(5),
        );
        assert_eq!(after, SLOTS - 1);
        assert!(held.get());
    }
}
