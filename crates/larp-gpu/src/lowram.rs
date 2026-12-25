//! Keeping less of what the layer holds for speed on a PC with 16 GiB or
//! less physical memory (`LARP_LOW_RAM`).
//!
//! When free physical memory or Windows' commit headroom runs low during long
//! sessions on 16 GiB machines, aggressive host-copy and spare-heap retention
//! can push the process toward commit limits and paging hitches:
//! - idle host copies with a side in system RAM go after 5 s (`idle_ms`), and
//!   after 2 s when Windows' commit headroom drops below [`TIGHT_HEADROOM`];
//! - empty PC-memory spare heaps (`Upload`, `ReadBack`, `Shared`) are retired
//!   once empty for 5 s (`heaps::trim_idle_pc_spares`).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// Physical RAM threshold (whole GiB, rounded down). A 16 GB PC reports 15.
const SMALL_PC_GIB: u64 = 16;

/// Windows commit headroom floor below which idle retention tightens to 2 s.
const TIGHT_HEADROOM: u64 = 4 << 30;

/// Free physical RAM floor below which idle retention tightens to 2 s even when
/// Windows reports large pagefile-backed commit headroom.
const TIGHT_PHYS_FREE: u64 = 3 << 30;

/// Commit headroom check interval during background sweeps.
const LOOK_EVERY_MS: u64 = 5_000;

/// Idle retention caps when low-RAM mode is active.
const IDLE_MS: u64 = 8_000;
const TIGHT_IDLE_MS: u64 = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    AskedOn,
    AskedOff,
    SmallPc,
    LargePc,
    Unknown,
}

impl Why {
    fn text(self) -> &'static str {
        match self {
            Why::AskedOn => "asked (LARP_LOW_RAM=1)",
            Why::AskedOff => "asked off (LARP_LOW_RAM=0)",
            Why::SmallPc => "16 GiB of physical memory or less",
            Why::LargePc => "more than 16 GiB of physical memory",
            Why::Unknown => "the physical memory could not be read",
        }
    }
}

fn decide(asked: Option<&str>, ram_gib: Option<u64>) -> (bool, Why) {
    let asked = asked.map(|v| v.trim().to_ascii_lowercase());
    match asked.as_deref() {
        Some("1" | "on" | "true" | "yes") => (true, Why::AskedOn),
        Some("0" | "off" | "false" | "no") => (false, Why::AskedOff),
        _ => match ram_gib {
            Some(gib) if gib <= SMALL_PC_GIB => (true, Why::SmallPc),
            Some(_) => (false, Why::LargePc),
            None => (false, Why::Unknown),
        },
    }
}

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("LARP_LOW_RAM").ok();
        let ram_gib = crate::pipeline::total_ram_gib();
        let (on, why) = decide(asked.as_deref(), ram_gib);
        tracing::info!(
            on,
            why = why.text(),
            ram_gib = ?ram_gib,
            "memory: low-RAM mode (LARP_LOW_RAM; trims idle host copies and PC spare heaps on <=16 GiB systems)"
        );
        on
    })
}

static TIGHT: AtomicBool = AtomicBool::new(false);
static LOOKED: AtomicU64 = AtomicU64::new(0);
static TIGHT_SAID: AtomicBool = AtomicBool::new(false);

fn tight_for(on: bool, headroom: Option<u64>, phys_free: Option<u64>) -> bool {
    on && (headroom.is_some_and(|h| h < TIGHT_HEADROOM)
        || phys_free.is_some_and(|p| p < TIGHT_PHYS_FREE))
}

pub(crate) fn look() {
    if !on() {
        return;
    }
    let now = crate::host::now_ms();
    let last = LOOKED.load(Relaxed);
    if last != 0 && now < last + LOOK_EVERY_MS {
        return;
    }
    if LOOKED.compare_exchange(last, now.max(1), Relaxed, Relaxed).is_err() {
        return;
    }
    let headroom = crate::host::available_commit_headroom();
    let phys_free = crate::host::available_physical_ram();
    let tight = tight_for(true, headroom, phys_free);
    let was = TIGHT.swap(tight, Relaxed);
    if tight && !was {
        let headroom_mib = headroom.map_or(0, |h| h >> 20);
        let phys_free_mib = phys_free.map_or(0, |p| p >> 20);
        if !TIGHT_SAID.swap(true, Relaxed) {
            tracing::info!(
                headroom_mib,
                phys_free_mib,
                floor_mib = TIGHT_HEADROOM >> 20,
                phys_floor_mib = TIGHT_PHYS_FREE >> 20,
                "memory: Windows commit headroom or physical free RAM is low (LARP_LOW_RAM); idle host copies let go after 2 s"
            );
        } else {
            tracing::debug!(
                headroom_mib,
                phys_free_mib,
                "memory: Windows commit headroom or physical free RAM is low again (LARP_LOW_RAM)"
            );
        }
    }
}

fn idle_ms_for(ms: u64, on: bool, tight: bool) -> u64 {
    match (on, tight) {
        (false, _) => ms,
        (true, false) => ms.min(IDLE_MS),
        (true, true) => ms.min(TIGHT_IDLE_MS),
    }
}

pub(crate) fn idle_ms(ms: u64) -> u64 {
    let mode = on();
    idle_ms_for(ms, mode, mode && TIGHT.load(Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_follows_physical_ram() {
        assert_eq!(decide(None, Some(15)), (true, Why::SmallPc));
        assert_eq!(decide(None, Some(16)), (true, Why::SmallPc));
        assert_eq!(decide(None, Some(17)), (false, Why::LargePc));
        assert_eq!(decide(None, None), (false, Why::Unknown));
        assert_eq!(decide(Some("0"), Some(16)), (false, Why::AskedOff));
        assert_eq!(decide(Some("1"), Some(32)), (true, Why::AskedOn));
    }

    #[test]
    fn tight_caps_idle_retention() {
        assert!(!tight_for(false, Some(0), Some(0)));
        assert!(tight_for(true, Some(TIGHT_HEADROOM - 1), Some(TIGHT_PHYS_FREE)));
        assert!(tight_for(true, Some(TIGHT_HEADROOM), Some(TIGHT_PHYS_FREE - 1)));
        assert!(!tight_for(true, Some(TIGHT_HEADROOM), Some(TIGHT_PHYS_FREE)));
        assert!(!tight_for(true, None, None));
        assert_eq!(idle_ms_for(10_000, false, true), 10_000);
        assert_eq!(idle_ms_for(10_000, true, false), 8_000);
        assert_eq!(idle_ms_for(10_000, true, true), 2_000);
    }
}
