//! System commit pressure monitoring and adaptive cache shedding
//! (`LARP_COMMIT_PRESSURE`, default on on Windows, off on Wine/Proton).
//!
//! Tracks growable and live commit headroom (including automatic Windows page
//! file expansion via `crate::overlay::pagefile::growth`) and transitions
//! between `Normal`, `Tight`, and `Critical` tiers with hysteresis so kept
//! mip caches, empty pools, and preload work stay safe on 8 GB and 16 GB PCs.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let asked = std::env::var("LARP_COMMIT_PRESSURE").ok().and_then(|v| {
            let v = v.trim().to_ascii_lowercase();
            match v.as_str() {
                "1" | "on" | "true" | "yes" => Some(true),
                "0" | "off" | "false" | "no" => Some(false),
                _ => None,
            }
        });
        let wine = crate::vendor::runs_under_wine();
        let vm_asked = std::env::var("HYPERPORT_VIRTUAL_MEMORY").ok().and_then(|v| {
            match v.trim().to_ascii_lowercase().as_str() {
                "0" | "off" | "false" | "no" | "disabled" => Some(false),
                _ => None,
            }
        });
        let on = enabled_for(asked.or(vm_asked), wine);
        if asked.is_some() || vm_asked.is_some() || wine {
            let why = if asked.is_some() {
                "set by LARP_COMMIT_PRESSURE"
            } else if vm_asked.is_some() {
                "disabled by HYPERPORT_VIRTUAL_MEMORY"
            } else {
                "off by default under Wine"
            };
            tracing::info!(enabled = on, wine, "commit pressure: {why}");
        }
        on
    })
}

fn enabled_for(asked: Option<bool>, wine: bool) -> bool {
    asked.unwrap_or(!wine)
}

const GIB: u64 = 1 << 30;
pub(crate) const TIGHT_BELOW: u64 = 3 << 30;
pub(crate) const NORMAL_FROM: u64 = 5 << 30;
const LIVE_TIGHT_GROWABLE_BELOW: u64 = 8 * GIB;
const LIVE_TIGHT_GROWABLE_FROM: u64 = 10 * GIB;
pub(crate) const CRITICAL_BELOW: u64 = 3 << 29;
pub(crate) const TIGHT_FROM: u64 = 5 << 29;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CommitPressure {
    Normal = 0,
    Tight = 1,
    Critical = 2,
}

impl CommitPressure {
    fn from_stored(value: u8) -> Self {
        match value {
            1 => Self::Tight,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }

    pub(crate) fn after(was: Self, headroom: u64) -> Self {
        if headroom >= NORMAL_FROM {
            return Self::Normal;
        }
        if headroom < CRITICAL_BELOW {
            return Self::Critical;
        }
        match was {
            Self::Normal if headroom < TIGHT_BELOW => Self::Tight,
            Self::Normal => Self::Normal,
            Self::Tight => Self::Tight,
            Self::Critical if headroom >= TIGHT_FROM => Self::Tight,
            Self::Critical => Self::Critical,
        }
    }

    fn action(self) -> &'static str {
        match self {
            Self::Normal => "kept caches and empty pools restored to normal ceilings",
            Self::Tight => "halved kept mip ceilings and trimmed idle pools",
            Self::Critical => "paused optional pre-loads and aggressively trimmed caches",
        }
    }
}

static LEVEL: AtomicU8 = AtomicU8::new(CommitPressure::Normal as u8);
static WARNED: AtomicU8 = AtomicU8::new(0);

pub(crate) fn current() -> CommitPressure {
    CommitPressure::from_stored(LEVEL.load(Ordering::Relaxed))
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Reading {
    pub(crate) used: u64,
    pub(crate) limit: u64,
    pub(crate) ceiling: u64,
    pub(crate) ram_total: u64,
    pub(crate) ram_free: u64,
}

const RAM_TIGHT_BELOW: u64 = 9 << 28; // 2.25 GiB physical free RAM
const RAM_CRITICAL_BELOW: u64 = 1 << 30; // 1.0 GiB physical free RAM
const RAM_EMERGENCY_BELOW: u64 = 512 << 20; // 512 MiB immediate physical RAM emergency
const RAM_TIGHT_FROM: u64 = 3 << 29; // 1.5 GiB hysteresis leaving Critical
const RAM_NORMAL_FROM: u64 = 3 << 30; // 3.0 GiB physical free RAM hysteresis
const RAM_CRITICAL_SAMPLES: u8 = 2;
static RAM_CRIT_STREAK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    Commit,
    PhysicalRam,
    Both,
}

impl Trigger {
    fn reason(self) -> &'static str {
        match self {
            Self::Commit => "Windows commit headroom low",
            Self::PhysicalRam => "physical RAM headroom low",
            Self::Both => "commit and physical RAM headroom low",
        }
    }
}

impl Reading {
    #[cfg(windows)]
    pub(crate) fn sample_system() -> Option<Self> {
        use windows_sys::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
        let mut perf = PERFORMANCE_INFORMATION {
            cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32,
            ..Default::default()
        };
        // SAFETY: valid sized `PERFORMANCE_INFORMATION` buffer.
        if unsafe { K32GetPerformanceInfo(&mut perf, perf.cb) } == 0 {
            return None;
        }
        let page = perf.PageSize as u64;
        let used = (perf.CommitTotal as u64).saturating_mul(page);
        let limit = (perf.CommitLimit as u64).saturating_mul(page);
        let ram_total = (perf.PhysicalTotal as u64).saturating_mul(page);
        let ram_free = (perf.PhysicalAvailable as u64).saturating_mul(page);
        let growth = crate::overlay::pagefile::growth();
        Some(Self { used, limit, ceiling: limit.saturating_add(growth), ram_total, ram_free })
    }

    #[cfg(not(windows))]
    pub(crate) fn sample_system() -> Option<Self> {
        None
    }

    #[cfg(test)]
    pub(crate) fn level_after(self, was: CommitPressure) -> CommitPressure {
        self.level_after_debounced(was, RAM_CRITICAL_SAMPLES)
    }

    pub(crate) fn level_after_debounced(self, was: CommitPressure, ram_crit_streak: u8) -> CommitPressure {
        use CommitPressure::{Critical, Normal, Tight};
        let room = self.growable_headroom();
        let mut level = CommitPressure::after(was, room);
        let (live_limit, room_limit) = match was {
            Normal => (TIGHT_BELOW, LIVE_TIGHT_GROWABLE_BELOW),
            Tight | Critical => (NORMAL_FROM, LIVE_TIGHT_GROWABLE_FROM),
        };
        if level == Normal && room < room_limit && self.live_headroom() < live_limit {
            level = Tight;
        }
        // System-managed pagefiles inflate `ceiling` well past physical RAM,
        // so also enforce physical RAM headroom hysteresis on Windows PCs.
        // Require 2 consecutive low samples before entering Critical from RAM
        // alone (unless free physical RAM falls under the 512 MiB emergency floor).
        if self.ram_total != 0 {
            let ram_critical = self.ram_free < RAM_EMERGENCY_BELOW
                || (self.ram_free < RAM_CRITICAL_BELOW && (was == Critical || ram_crit_streak >= RAM_CRITICAL_SAMPLES))
                || (was == Critical && self.ram_free < RAM_TIGHT_FROM);
            if ram_critical {
                level = Critical;
            } else if level < Tight
                && (self.ram_free < RAM_TIGHT_BELOW
                    || (was >= Tight && self.ram_free < RAM_NORMAL_FROM))
            {
                level = Tight;
            }
        }
        level
    }

    fn trigger(self, was: CommitPressure) -> Trigger {
        let commit_level = CommitPressure::after(was, self.growable_headroom());
        let commit_tight = commit_level > CommitPressure::Normal
            || (self.growable_headroom() < if was == CommitPressure::Normal { LIVE_TIGHT_GROWABLE_BELOW } else { LIVE_TIGHT_GROWABLE_FROM }
                && self.live_headroom() < if was == CommitPressure::Normal { TIGHT_BELOW } else { NORMAL_FROM });
        let ram_tight = self.ram_total != 0
            && (self.ram_free < RAM_TIGHT_BELOW || (was >= CommitPressure::Tight && self.ram_free < RAM_NORMAL_FROM));
        match (commit_tight, ram_tight) {
            (true, true) => Trigger::Both,
            (false, true) => Trigger::PhysicalRam,
            _ => Trigger::Commit,
        }
    }

    pub(crate) fn live_headroom(self) -> u64 {
        self.limit.saturating_sub(self.used)
    }

    pub(crate) fn growable(self) -> u64 {
        self.ceiling.saturating_sub(self.limit)
    }

    pub(crate) fn growable_headroom(self) -> u64 {
        self.ceiling.max(self.limit).saturating_sub(self.used)
    }
}

pub(crate) fn note(reading: Reading) {
    if !enabled() {
        return;
    }
    let streak = if reading.ram_total != 0 && reading.ram_free < RAM_CRITICAL_BELOW {
        RAM_CRIT_STREAK
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| Some(n.saturating_add(1)))
            .unwrap_or(0)
            .saturating_add(1)
    } else {
        RAM_CRIT_STREAK.store(0, Ordering::Release);
        0
    };
    let moved = LEVEL.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |stored| {
        let was = CommitPressure::from_stored(stored);
        let now = reading.level_after_debounced(was, streak) as u8;
        (now != stored).then_some(now)
    });
    let Ok(stored) = moved else {
        return;
    };
    let was = CommitPressure::from_stored(stored);
    let now = reading.level_after_debounced(was, streak);
    let trigger = reading.trigger(was);
    let bit = 1u8 << (now as u8);
    let first = now > was && WARNED.fetch_or(bit, Ordering::Relaxed) & bit == 0;
    if first {
        tracing::warn!(
            reason = trigger.reason(),
            used_mib = reading.used >> 20,
            limit_mib = reading.limit >> 20,
            growth_mib = reading.growable() >> 20,
            live_headroom_mib = reading.live_headroom() >> 20,
            growable_headroom_mib = reading.growable_headroom() >> 20,
            ram_free_mib = reading.ram_free >> 20,
            ram_total_mib = reading.ram_total >> 20,
            "commit pressure: {was:?} -> {now:?}: {}; {}",
            trigger.reason(),
            now.action()
        );
    } else {
        tracing::info!(
            reason = trigger.reason(),
            used_mib = reading.used >> 20,
            limit_mib = reading.limit >> 20,
            growth_mib = reading.growable() >> 20,
            live_headroom_mib = reading.live_headroom() >> 20,
            growable_headroom_mib = reading.growable_headroom() >> 20,
            ram_free_mib = reading.ram_free >> 20,
            ram_total_mib = reading.ram_total >> 20,
            "commit pressure: {was:?} -> {now:?}; {}",
            now.action()
        );
    }
    if now > was {
        crate::cardmem::trim::wake();
    }
    if reading.ram_total != 0 && reading.ram_free < RAM_TIGHT_BELOW {
        let _ = crate::drivercache::on_low_ram(Some((reading.growable_headroom(), reading.ram_free)));
    }
}

#[cfg(test)]
mod tests {
    use super::CommitPressure::{Critical, Normal, Tight};
    use super::*;

    #[test]
    fn pressure_hysteresis_respects_growable_and_live_headroom() {
        let r = Reading { used: 10 * GIB, limit: 12 * GIB, ceiling: 17 * GIB, ram_total: 16 * GIB, ram_free: 6 * GIB };
        assert_eq!(r.level_after(Normal), Tight);
        let ample_growth = Reading { used: 10 * GIB, limit: 12 * GIB, ceiling: 30 * GIB, ram_total: 16 * GIB, ram_free: 6 * GIB };
        assert_eq!(ample_growth.level_after(Normal), Normal);
        let low_ram = Reading { used: 10 * GIB, limit: 20 * GIB, ceiling: 40 * GIB, ram_total: 16 * GIB, ram_free: 1500 << 20 };
        assert_eq!(low_ram.level_after(Normal), Tight);
        let crit_ram = Reading { used: 10 * GIB, limit: 20 * GIB, ceiling: 40 * GIB, ram_total: 16 * GIB, ram_free: 800 << 20 };
        assert_eq!(crit_ram.level_after(Normal), Critical);
        // Hysteresis prevents Tight <-> Critical thrashing around 1.0 GiB free RAM.
        let still_crit_ram = Reading { ram_free: 1200 << 20, ..crit_ram };
        assert_eq!(still_crit_ram.level_after(Critical), Critical);
        let recover_tight_ram = Reading { ram_free: 1700 << 20, ..crit_ram };
        assert_eq!(recover_tight_ram.level_after(Critical), Tight);
        let recover_normal_ram = Reading { ram_free: 3200 << 20, ..crit_ram };
        assert_eq!(recover_normal_ram.level_after(Tight), Normal);
        let critical = Reading { used: 19 * GIB, limit: 20 * GIB, ceiling: 20 * GIB, ram_total: 16 * GIB, ram_free: 6 * GIB };
        assert_eq!(critical.level_after(Normal), Critical);
        let recovery = Reading { used: 14 * GIB, limit: 20 * GIB, ceiling: 24 * GIB, ram_total: 16 * GIB, ram_free: 6 * GIB };
        assert_eq!(recovery.level_after(Critical), Normal);
    }

    #[test]
    fn physical_ram_debounce_and_trigger_classification() {
        let dip = Reading { used: 24 * GIB, limit: 68 * GIB, ceiling: 76 * GIB, ram_total: 16 * GIB, ram_free: 800 << 20 };
        assert_eq!(dip.level_after_debounced(Normal, 1), Tight);
        assert_eq!(dip.level_after_debounced(Normal, 2), Critical);
        assert_eq!(dip.trigger(Normal), Trigger::PhysicalRam);
        let emergency = Reading { ram_free: 400 << 20, ..dip };
        assert_eq!(emergency.level_after_debounced(Normal, 1), Critical);
        let commit_only = Reading { used: 66 * GIB, limit: 68 * GIB, ceiling: 68 * GIB, ram_total: 16 * GIB, ram_free: 8 * GIB };
        assert_eq!(commit_only.trigger(Normal), Trigger::Commit);
        let both = Reading { ram_free: 800 << 20, ..commit_only };
        assert_eq!(both.trigger(Normal), Trigger::Both);
    }
}
