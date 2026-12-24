//! Tracks resting alias-pool host copies and evicts idle targets under memory
//! pressure (`LARP_COLD_TARGETS`, default `1` when near target; `always` to
//! test unconditionally; `0` disables).
//!
//! When an alias-pool resource is given its own committed backing on larger
//! or mixed adapters, targets used only for isolated scenes or transitions
//! remain resident for the session. Once a copy stays unreferenced in
//! `UNDEFINED` layout past its rest threshold, `evict_at_rest` releases its
//! backing while preserving views and GPU addresses; the next barrier or draw
//! use calls `bring_back` before queue submission.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use crate::cardmem::Figures;
use crate::resource::HostTexture;

const REST: u32 = 60;
const LEAST: u64 = 4 << 20;
const TICKS: u32 = 1000 / crate::cardmem::trim::rules::TICK_MS as u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Never,
    Short,
    Always,
}

fn mode_of(value: Option<&str>) -> Mode {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => Mode::Never,
        Some("always") => Mode::Always,
        Some("1" | "on" | "true" | "yes") | None => Mode::Short,
        _ => Mode::Short,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = mode_of(std::env::var("LARP_COLD_TARGETS").ok().as_deref());
        tracing::info!(
            ?mode,
            "alias pool: idle copy eviction (LARP_COLD_TARGETS, default on under pressure)"
        );
        mode
    })
}

fn short(f: Figures) -> bool {
    f.budget != 0 && f.used >= f.target() / 10 * 9
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rest {
    used: u32,
    returns: u32,
    away: bool,
}

impl Rest {
    fn look(&mut self, n: u32, named: u32, away: bool) -> u32 {
        let rests = n.saturating_sub(named);
        self.used = self.used.saturating_add(u32::from(rests == 0));
        self.returns += u32::from(self.away && !away);
        self.away = away;
        rests
    }

    fn due(&self, rests: u32) -> bool {
        rests >= (REST << self.returns.min(5)).max(self.used)
    }
}

struct Member {
    copy: Weak<HostTexture>,
    stays: bool,
    rest: Rest,
}

static MEMBERS: Mutex<Vec<Member>> = Mutex::new(Vec::new());

fn members() -> MutexGuard<'static, Vec<Member>> {
    MEMBERS.lock().unwrap_or_else(|e| e.into_inner())
}

static LOOK: AtomicU32 = AtomicU32::new(1);
static STARTED: AtomicU64 = AtomicU64::new(0);
static AWAY: AtomicU64 = AtomicU64::new(0);
static EVICTED: AtomicU64 = AtomicU64::new(0);
static RETURNED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn now() -> u32 {
    LOOK.load(Relaxed)
}

pub(crate) fn away_bytes() -> u64 {
    AWAY.load(Relaxed)
}

pub(crate) fn away(bytes: u64) {
    AWAY.fetch_add(bytes, Relaxed);
    EVICTED.fetch_add(1, Relaxed);
}

pub(crate) fn not_away(bytes: u64, returned: bool) {
    AWAY.fetch_sub(bytes, Relaxed);
    RETURNED.fetch_add(u64::from(returned), Relaxed);
}

pub(crate) fn made(at: usize, copy: &Arc<HostTexture>, stays: bool) {
    if at != 0 && !copy.pooled() && crate::regions::pool_at(at).is_some() {
        members().push(Member { copy: Arc::downgrade(copy), stays, rest: Rest::default() });
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[allow(dead_code)]
pub(crate) struct Found {
    copies: u32,
    mb: u64,
    in_use_mb: u64,
    resting_mb: u64,
    could_go_mb: u64,
    pub(crate) away_mb: u64,
    never_named_mb: u64,
    pub(crate) evicted: u64,
    pub(crate) returned: u64,
}

static FOUND: Mutex<Found> = Mutex::new(Found {
    copies: 0,
    mb: 0,
    in_use_mb: 0,
    resting_mb: 0,
    could_go_mb: 0,
    away_mb: 0,
    never_named_mb: 0,
    evicted: 0,
    returned: 0,
});

pub(crate) fn summary() -> Found {
    let found = *FOUND.lock().unwrap_or_else(|e| e.into_inner());
    Found {
        away_mb: away_bytes() >> 20,
        evicted: EVICTED.load(Relaxed),
        returned: RETURNED.load(Relaxed),
        ..found
    }
}

pub(crate) fn tick(figures: Option<Figures>) {
    static TICK: AtomicU32 = AtomicU32::new(0);
    if TICK.fetch_add(1, Relaxed).is_multiple_of(TICKS) && crate::draw::world_drawn_for().is_some() {
        look(figures);
    }
}

fn look(figures: Option<Figures>) {
    let n = LOOK.fetch_add(1, Relaxed);
    let (started, finished) = crate::host::submissions();
    let idle = finished >= STARTED.swap(started, Relaxed);
    let mode = mode();
    let evicts = idle && (mode == Mode::Always || mode == Mode::Short && figures.is_some_and(short));
    let mut all = std::mem::take(&mut *members());
    let [mut bytes, mut in_use, mut resting, mut could_go, mut never] = [0u64; 5];
    let mut kept = 0;
    let mut largest: Option<(Arc<HostTexture>, u32, usize)> = None;
    all.retain_mut(|m| {
        let Some(copy) = m.copy.upgrade() else { return false };
        let at = kept;
        kept += 1;
        let (named, size) = (copy.named(), copy.bytes());
        let rests = m.rest.look(n, named, copy.away());
        bytes += size;
        if named == 0 {
            never += size;
        } else if rests == 0 {
            in_use += size;
        } else if rests >= REST {
            resting += size;
            if size >= LEAST && !m.stays && !copy.fed() && !m.rest.away && copy.in_no_layout() {
                could_go += size;
                if evicts && m.rest.due(rests) && largest.as_ref().is_none_or(|(l, ..)| l.bytes() < size) {
                    largest = Some((copy, named, at));
                }
            }
        }
        true
    });
    if let Some((copy, named, at)) = largest
        && copy.evict_at_rest(named)
    {
        all[at].rest.away = true;
        tracing::info!(
            texture = copy.said(),
            mb = copy.bytes() >> 20,
            rested_s = n - named,
            used_s = all[at].rest.used,
            returns = all[at].rest.returns,
            away_mb = away_bytes() >> 20,
            "alias pool: evicted idle target"
        );
    }
    {
        let mut members = members();
        all.append(&mut members);
        *members = all;
    }
    *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Found {
        copies: kept as u32,
        mb: bytes >> 20,
        in_use_mb: in_use >> 20,
        resting_mb: resting >> 20,
        could_go_mb: could_go >> 20,
        never_named_mb: never >> 20,
        ..Found::default()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_wait_scales_exponentially_after_reloads() {
        let mut effect = Rest::default();
        assert_eq!(effect.look(10, 10, false), 0);
        assert_eq!(effect.look(69, 10, false), 59);
        assert!(!effect.due(59) && effect.due(60));
        effect.look(71, 10, true);
        effect.look(72, 10, true);
        assert_eq!((effect.look(73, 73, false), effect.returns), (0, 1));
        assert!(!effect.due(119) && effect.due(120));
    }

    #[test]
    fn mode_parses_default_pressure_and_explicit_overrides() {
        assert_eq!(mode_of(None), Mode::Short);
        assert_eq!(mode_of(Some("1")), Mode::Short);
        assert_eq!(mode_of(Some("always")), Mode::Always);
        assert_eq!(mode_of(Some("0")), Mode::Never);
        assert_eq!(mode_of(Some("off")), Mode::Never);
    }

    #[test]
    fn short_triggers_at_ninety_percent_of_target() {
        let f = Figures { budget: 15 << 30, system: 15 << 30, used: 0 };
        let near = f.target() / 10 * 9;
        assert!(!short(Figures { used: near - 1, ..f }));
        assert!(short(Figures { used: near, ..f }));
    }
}
