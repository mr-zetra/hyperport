//! Background VRAM trimmer (`LARP_VRAM_TRIM`, default on): samples card
//! memory every 250 ms at below-normal priority, retires cold mip batches
//! above 80% target (and on >12 GiB cards whose DXGI budget dropped), and
//! releases empty heaps and spare caches at 88%+ / over-budget.

pub(crate) mod rules;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rules::{Load, Tier};

fn parse_trim_enabled(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = parse_trim_enabled(std::env::var("LARP_VRAM_TRIM").ok().as_deref());
        tracing::info!(
            on,
            "card memory: background VRAM trim (LARP_VRAM_TRIM: cold mips on large cards, empty heaps & spare caches at 88%+/over-budget)"
        );
        on
    })
}

pub(crate) trait Sources {
    fn now_ms(&self) -> u64;
    fn release_empty_heaps(&mut self, tier: Tier) -> u64;
    fn sweep(&mut self);
}

pub(crate) const HEAP_COOLDOWN_LEAST_MS: u64 = 1_000;
pub(crate) const HEAP_COOLDOWN_MOST_MS: u64 = 30_000;
const SWEEP_TICKS: u64 = 1000 / rules::TICK_MS;

pub(crate) struct State {
    tier: Tier,
    ticks: u64,
    heaps_after_ms: u64,
    heaps_cooldown_ms: u64,
}

impl State {
    pub(crate) const fn new() -> Self {
        Self { tier: Tier::Calm, ticks: 0, heaps_after_ms: 0, heaps_cooldown_ms: 0 }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Tick {
    pub(crate) tier: Option<Tier>,
    pub(crate) was: Option<Tier>,
    pub(crate) released: bool,
    pub(crate) released_bytes: u64,
}

pub(crate) fn step(state: &mut State, load: Option<Load>, sources: &mut impl Sources, tiered: bool) -> Tick {
    state.ticks = state.ticks.saturating_add(1);
    let was = state.tier;
    let tier = load.filter(|_| tiered).map_or(Tier::Calm, |l| rules::tier(&l, was));
    state.tier = tier;
    let entered_over = tier == Tier::Over && was < Tier::Over;
    if entered_over || state.ticks.is_multiple_of(SWEEP_TICKS) {
        sources.sweep();
    }
    let mut out = Tick { tier: Some(tier), was: Some(was), ..Tick::default() };
    if tier < Tier::Critical {
        return out;
    }
    let now = sources.now_ms();
    if now < state.heaps_after_ms && !entered_over {
        return out;
    }
    out.released = true;
    out.released_bytes = sources.release_empty_heaps(tier);
    state.heaps_cooldown_ms = if out.released_bytes > 0 {
        HEAP_COOLDOWN_LEAST_MS
    } else {
        state.heaps_cooldown_ms.saturating_mul(2).clamp(HEAP_COOLDOWN_LEAST_MS, HEAP_COOLDOWN_MOST_MS)
    };
    state.heaps_after_ms = now.saturating_add(state.heaps_cooldown_ms);
    out
}

static TIER: AtomicU8 = AtomicU8::new(Tier::Calm as u8);

/// Current 5-tier VRAM pressure index (0 Calm .. 4 Over-budget).
pub(crate) fn tier_level() -> u8 {
    TIER.load(Ordering::Relaxed)
}
static STATE: Mutex<State> = Mutex::new(State::new());
static AT_ONCE: AtomicBool = AtomicBool::new(false);
static THREAD: OnceLock<std::thread::Thread> = OnceLock::new();
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

pub(crate) fn start() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.load(Ordering::Relaxed) || STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let made = std::thread::Builder::new().name("larp-vram-trim".to_owned()).spawn(|| {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        // SAFETY: lowering our own background worker thread priority.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
        let tiered = on();
        let mut said = Said::default();
        let mut next = Instant::now() + Duration::from_millis(rules::TICK_MS);
        loop {
            std::thread::park_timeout(next.saturating_duration_since(Instant::now()));
            let fresh = AT_ONCE.swap(false, Ordering::AcqRel);
            let periodic = periodic_due(&mut next, Instant::now());
            if fresh || periodic {
                live_tick(fresh, periodic, tiered, &mut said);
            }
        }
    });
    match made {
        Ok(handle) => {
            let _ = THREAD.set(handle.thread().clone());
        }
        Err(e) => tracing::warn!(error = %e, "card memory: no thread for the VRAM trim"),
    }
}

pub(crate) fn wake() {
    AT_ONCE.store(true, Ordering::Release);
    if let Some(thread) = THREAD.get() {
        thread.unpark();
    }
}

pub(crate) fn watch_adapter(adapter: &Option<windows::Win32::Graphics::Dxgi::IDXGIAdapter3>) {
    let Some(adapter) = adapter.clone() else { return };
    let _ = std::thread::Builder::new().name("larp-dxgi-budget".into()).spawn(move || {
        use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
        // SAFETY: plain unnamed auto-reset event.
        let Ok(event) = (unsafe { CreateEventW(None, false, false, None) }) else { return };
        // SAFETY: valid IDXGIAdapter3 and event handle.
        let Ok(cookie) = (unsafe { adapter.RegisterVideoMemoryBudgetChangeNotificationEvent(event) }) else {
            // SAFETY: valid event handle.
            unsafe { let _ = CloseHandle(event); }
            return;
        };
        tracing::info!("card memory: DXGI budget change notification active");
        loop {
            // SAFETY: waits until OS updates adapter video memory budget.
            if unsafe { WaitForSingleObject(event, INFINITE) } != WAIT_OBJECT_0 {
                break;
            }
            wake();
            // Coalesce rapid WDDM budget-change micro-storms under memory pressure
            // so larp-vram-trim never spins >10 Hz polling DXGI.
            std::thread::sleep(Duration::from_millis(100));
        }
        // SAFETY: unregister cookie and close event before exit.
        unsafe {
            adapter.UnregisterVideoMemoryBudgetChangeNotification(cookie);
            let _ = CloseHandle(event);
        }
    });
}

/// Releases empty GPU heaps and spill caches during an upscaler or frame
/// generator switch, and trims cold mips synchronously (plus emergency kept-mip
/// eviction when already tight/spilling) before replacement pools allocate.
pub(crate) fn trim_now_for_switch() {
    if !on() {
        return;
    }
    crate::sharpen::trim_disabled();
    let figures = figures_readonly(true);
    let shared = crate::cardmem::shared_spill();
    let tight = shared >= (256 << 20)
        || figures.is_some_and(|f| f.budget != 0 && f.used.saturating_mul(100) >= f.budget.saturating_mul(80));
    if tight {
        crate::host::reclaim_idle_aux_lists();
        let _ = crate::heaps::let_go_empty_now();
        let _ = crate::ownedslab::trim_all_idle();
        let _ = crate::mips::drop_kept_now();
    }
    let mut live = Live;
    live.release_empty_heaps(Tier::Over);
    let _ = crate::cardmem::trim_spill_caches();
    if let Some(f) = figures
        && (f.used > f.target() || shared >= (512 << 20))
    {
        crate::mips::trim_cold_for_spill(f);
    }
}

/// Aggressive trim pass before repromoting evicted every-frame heaps out of
/// WDDM shared system memory back into dedicated VRAM.
pub(crate) fn trim_now_for_spill_recovery() {
    if !on() {
        return;
    }
    crate::sharpen::trim_disabled();
    crate::host::reclaim_idle_aux_lists();
    let _ = crate::heaps::let_go_empty_now();
    let _ = crate::ownedslab::trim_all_idle();
    let _ = crate::mips::drop_kept_now();
    let mut live = Live;
    live.release_empty_heaps(Tier::Over);
    let _ = crate::cardmem::trim_spill_caches();
    if let Some(f) = figures_readonly(true) {
        crate::mips::trim_cold_for_spill(f);
    }
}

fn since_start_ms() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64
}

struct Live;

impl Sources for Live {
    fn now_ms(&self) -> u64 {
        since_start_ms()
    }

    fn release_empty_heaps(&mut self, tier: Tier) -> u64 {
        let card = || crate::hostmem::now().total(crate::hostmem::Place::Card);
        let before = card();
        crate::card_pool::trim(usize::from(tier < Tier::Over));
        let queued = crate::heaps::trim_idle_card_spare();
        let objects = if tier >= Tier::Over { crate::rt::trim_spare_slabs() } else { 0 };
        let direct_bytes = before.saturating_sub(card());
        let bytes = direct_bytes.saturating_add(queued);
        if bytes == 0 && objects > 0 { 1 } else { bytes }
    }

    fn sweep(&mut self) {
        crate::ownedslab::sweep();
    }
}

#[derive(Default)]
struct Said {
    ticks: u64,
    releases: u64,
}

fn figures_readonly(fresh: bool) -> Option<super::Figures> {
    if fresh {
        return super::fresh_figures();
    }
    super::LOOK
        .try_lock()
        .ok()
        .and_then(|g| g.figures)
        .or_else(super::fresh_figures)
}

fn periodic_due(next: &mut Instant, now: Instant) -> bool {
    if now < *next {
        return false;
    }
    *next = now + Duration::from_millis(rules::TICK_MS);
    true
}

fn cold_mips_due(f: super::Figures, tier: Tier, dedicated: impl FnOnce() -> u64) -> bool {
    let _ = dedicated;
    f.trim_cold() || (tier >= Tier::Critical && f.budget != 0)
}

fn cold_mips_due_with_shared(f: super::Figures, tier: Tier, dedicated: impl FnOnce() -> u64, shared: u64) -> bool {
    let early = crate::vendor::early_tight_vram_trim(f.system);
    cold_mips_due(f, tier, dedicated)
        || (f.budget != 0
            && (tier >= Tier::Over
                || (tier >= Tier::Warm && (early || shared >= (128 << 20)))))
}

fn live_tick(at_once: bool, periodic: bool, tiered: bool, said: &mut Said) {
    let figures = figures_readonly(at_once);
    let load = figures.map(|f| Load { used: f.used, budget: f.budget });
    let tick = {
        let mut state = STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        step(&mut state, load, &mut Live, tiered)
    };
    let tier = tick.tier.unwrap_or(Tier::Calm);
    if tiered && periodic {
        crate::coldtargets::tick(figures);
        if let Some(f) = figures.filter(|&f| {
            cold_mips_due_with_shared(f, tier, super::dedicated_bytes, super::shared_spill())
        }) {
            crate::mips::trim_cold(f);
        }
    }
    TIER.store(tier as u8, Ordering::Relaxed);
    COUNTS[0].fetch_add(1, Ordering::Relaxed);
    COUNTS[1].fetch_add(u64::from(at_once), Ordering::Relaxed);
    if tick.released {
        COUNTS[2].fetch_add(1, Ordering::Relaxed);
        COUNTS[3].fetch_add(tick.released_bytes, Ordering::Relaxed);
    }
    said.ticks += 1;
    let changed = tick.was != tick.tier;
    let releases = COUNTS[2].load(Ordering::Relaxed);
    if changed || (said.ticks >= 30_000 / rules::TICK_MS && releases != said.releases) {
        said.ticks = 0;
        said.releases = releases;
        let l = load.unwrap_or(Load { used: 0, budget: 0 });
        tracing::info!(
            "vram trim: tier {}{}; use {}% ({} / {} MB); {} releases ({} MB)",
            tier.name(),
            if changed { format!(" (was {})", tick.was.unwrap_or(Tier::Calm).name()) } else { String::new() },
            l.used_pct(),
            l.used >> 20,
            l.budget >> 20,
            releases,
            COUNTS[3].load(Ordering::Relaxed) >> 20,
        );
    }
}

pub(crate) fn summary_line() -> String {
    format!(
        "; vram trim (LARP_VRAM_TRIM {}): tier {}, {} ticks ({} wakes), {} releases ({} MB)",
        if on() { "on" } else { "off" },
        Tier::of(TIER.load(Ordering::Relaxed)).name(),
        COUNTS[0].load(Ordering::Relaxed),
        COUNTS[1].load(Ordering::Relaxed),
        COUNTS[2].load(Ordering::Relaxed),
        COUNTS[3].load(Ordering::Relaxed) >> 20,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        ms: u64,
        releases: u32,
        gives: u64,
        sweeps: u32,
    }

    impl Sources for Fake {
        fn now_ms(&self) -> u64 {
            self.ms
        }
        fn release_empty_heaps(&mut self, _: Tier) -> u64 {
            self.releases += 1;
            self.gives
        }
        fn sweep(&mut self) {
            self.sweeps += 1;
        }
    }

    const GIB: u64 = 1 << 30;

    #[test]
    fn refusal_wakes_cannot_starve_or_multiply_cold_passes() {
        let start = Instant::now();
        let mut next = start + Duration::from_millis(rules::TICK_MS);
        let due: Vec<_> = (1u64..=20)
            .filter(|&i| periodic_due(&mut next, start + Duration::from_millis(i * 50)))
            .collect();
        assert_eq!(due, [5, 10, 15, 20]);
        let late = start + Duration::from_secs(10);
        assert!(periodic_due(&mut next, late));
        assert!(!periodic_due(&mut next, late));
    }

    #[test]
    fn critical_dxgi_cut_keeps_cold_relief_across_vram_tiers() {
        let f = super::super::Figures { budget: 11 * GIB, system: 11 * GIB, used: 10 * GIB };
        let tier = rules::tier(&Load { used: f.used, budget: f.budget }, Tier::Calm);
        assert_eq!(tier, Tier::Critical);
        assert!(cold_mips_due(f, tier, || 16 * GIB));
        for dedicated in [6 * GIB, 8 * GIB, 12 * GIB] {
            assert!(cold_mips_due(f, tier, || dedicated));
        }
    }

    #[test]
    fn warm_tight_trim_activates_for_all_8gb_gpus() {
        let f = super::super::Figures { budget: 7 * GIB, system: 8 * GIB, used: 6 * GIB };
        assert!(cold_mips_due_with_shared(f, Tier::Warm, || 8 * GIB, 0));
        // >12 GiB card below its own 80% trim_cold threshold stays calm at Warm unless shared >= 128 MiB.
        let large = super::super::Figures { budget: 15 * GIB, system: 16 * GIB, used: 10 * GIB };
        assert!(!cold_mips_due_with_shared(large, Tier::Warm, || 16 * GIB, 0));
        assert!(cold_mips_due_with_shared(large, Tier::Warm, || 16 * GIB, 128 << 20));
        // 12 GiB card (> 9 GiB) also stays calm at Warm without shared spill.
        let mid = super::super::Figures { budget: 11 * GIB, system: 12 * GIB, used: 9 * GIB };
        assert!(!cold_mips_due_with_shared(mid, Tier::Warm, || 12 * GIB, 0));
    }

    #[test]
    fn trim_switch_defaults_on() {
        assert!(parse_trim_enabled(None));
        assert!(parse_trim_enabled(Some("1")));
        assert!(!parse_trim_enabled(Some("0")));
        assert!(!parse_trim_enabled(Some(" OFF ")));
        let _ = Fake { ms: 0, releases: 0, gives: 0, sweeps: 0 };
    }
}
