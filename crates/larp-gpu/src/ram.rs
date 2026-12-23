//! Host PC memory management: coordinated order in which the layer releases
//! system RAM back when physical RAM or commit headroom drops, plus summary
//! telemetry.
//!
//! `crate::heaps::second` samples free physical RAM and commit once a second
//! and decides for every subsystem, so none refills what another has just
//! released:
//!
//! | Free RAM | Action | Target |
//! | --- | --- | --- |
//! | below 6 GiB | freed streaming pages kept for reuse: 128 MiB at most | <=16 GiB RAM |
//! | below 3 GiB | none of those pages are kept | <=16 GiB RAM |
//! | below 2 GiB | no heap prefill; driver shader cache working-set trim | all |
//! | after [`HEAD_START`] s | upload spares but one, idle system heaps, kept pages, read pool | all |
//! | below 1 GiB | final upload spare | all |
//! | below `LARP_HOST_RAM_FLOOR_MB` | pause new card copies of host buffers | all |

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

const GIB: u64 = 1 << 30;
const HEAD_START: u32 = 2;
const COMMIT_SHORT: u64 = 3 * GIB;
const CRITICAL: u64 = GIB;
const CRITICAL_OVER: u64 = 3 * GIB / 2;
const LINE_MS: u64 = 10_000;
const GIVEN_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Memory {
    pub(crate) total: u64,
    pub(crate) free: u64,
    pub(crate) commit_limit: u64,
    pub(crate) commit_free: u64,
}

/// Physical RAM and Windows commit headroom in bytes, or None if the query fails.
pub(crate) fn memory() -> Option<Memory> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: dwLength names the size of the provided output structure.
    (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(Memory {
        total: m.ullTotalPhys,
        free: m.ullAvailPhys,
        commit_limit: m.ullTotalPageFile,
        commit_free: m.ullAvailPageFile,
    })
}

/// Process working set and committed private bytes (0 if unknown).
pub(crate) fn process() -> (u64, u64) {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut p = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: current process and writable output struct of declared size.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut p, p.cb) };
    (p.WorkingSetSize as u64, p.PagefileUsage as u64)
}

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub(crate) enum Source {
    KeptPages = 0,
    ReadBuffers = 1,
    Heaps = 2,
}

static GIVEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// Records `bytes` released due to low host memory.
pub(crate) fn gave(source: Source, bytes: u64) {
    GIVEN[source as usize].fetch_add(bytes, Relaxed);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Level {
    #[default]
    Normal,
    Low,
    Critical,
}

fn level(previous: Level, low: bool, headroom: Option<(u64, u64)>) -> Level {
    if !low {
        return Level::Normal;
    }
    let Some((commit, physical)) = headroom else {
        return if previous == Level::Normal { Level::Low } else { previous };
    };
    let over = if previous == Level::Critical { CRITICAL_OVER } else { CRITICAL };
    if commit.min(physical) < over { Level::Critical } else { Level::Low }
}

#[derive(Default)]
struct Relief {
    level: Level,
    seconds: u32,
    cache_first: bool,
}

impl Relief {
    fn step(&mut self, low: bool, headroom: Option<(u64, u64)>, ask_cache: impl FnOnce() -> bool) -> bool {
        self.level = level(self.level, low, headroom);
        if !low {
            (self.seconds, self.cache_first) = (0, false);
            return false;
        }
        let asked = ask_cache();
        if self.seconds == 0 {
            self.cache_first = asked;
        }
        self.seconds = self.seconds.saturating_add(1);
        let commit_short = headroom.is_none_or(|(commit, _)| commit < COMMIT_SHORT);
        commit_short || self.level == Level::Critical || !self.cache_first || self.seconds > HEAD_START
    }
}

#[derive(Default)]
struct Said {
    level: Level,
    at: Option<u64>,
}

impl Said {
    fn due(&mut self, level: Level, given: bool, now: u64) -> bool {
        let wait = if level != self.level {
            LINE_MS
        } else if given {
            GIVEN_MS
        } else {
            return false;
        };
        if self.at.is_some_and(|at| now.saturating_sub(at) < wait) {
            return false;
        }
        (self.level, self.at) = (level, Some(now));
        true
    }
}

static GIVING: AtomicBool = AtomicBool::new(false);

/// Whether the layer is actively reclaiming host-memory reserves.
pub(crate) fn giving() -> bool {
    GIVING.load(Relaxed)
}

/// Evaluates host RAM/commit pressure once per second and coordinates relief.
pub(crate) fn second(low: bool, headroom: Option<(u64, u64)>) -> bool {
    static STATE: Mutex<(Relief, Said)> = Mutex::new((
        Relief { level: Level::Normal, seconds: 0, cache_first: false },
        Said { level: Level::Normal, at: None },
    ));
    let (own, before, now) = {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let (relief, said) = &mut *state;
        let own = relief.step(low, headroom, || crate::drivercache::on_low_ram(headroom));
        let before = said.level;
        (own, before, said.due(relief.level, given(), crate::host::now_ms()).then_some(relief.level))
    };
    GIVING.store(own, Relaxed);
    if let Some(now) = now {
        line(&if before == now { format!("still {now:?}") } else { format!("{before:?} to {now:?}") });
    }
    own
}

pub(crate) fn start() {
    line("at the start");
}

pub(crate) fn end() {
    if given() {
        let [pages, reads, heaps] = take_given_mb();
        tracing::info!(
            let_go_pages_mb = pages,
            let_go_reads_mb = reads,
            let_go_heaps_mb = heaps,
            "PC memory: let go under pressure since the last line, at exit (estimates)"
        );
    }
}

fn given() -> bool {
    GIVEN.iter().any(|n| n.load(Relaxed) != 0)
}

fn take_given_mb() -> [u64; 3] {
    GIVEN.each_ref().map(|n| n.swap(0, Relaxed) >> 20)
}

fn line(when: &str) {
    let mb = |b: u64| b >> 20;
    let m = memory().unwrap_or_default();
    let (working_set, private) = process();
    let (held, held_free) = crate::hostmem::pc();
    let [pages, reads, heaps] = take_given_mb();
    tracing::info!(
        pressure = when,
        ram_mb = mb(m.total),
        ram_free_mb = mb(m.free),
        commit_limit_mb = mb(m.commit_limit),
        commit_free_mb = mb(m.commit_free),
        game_ram_mb = mb(working_set),
        game_commit_mb = mb(private),
        held_buffers_mb = mb(held),
        of_them_free_mb = mb(held_free),
        held_pages_mb = mb(crate::mips::kept_bytes()),
        held_reads_mb = ?crate::mips::read_pool_bytes().map(mb),
        driver_cache_mapped_mb = crate::drivercache::last_mapped_mb(),
        card_copies = crate::host::shadow_ram_ok(),
        let_go_pages_mb = pages,
        let_go_reads_mb = reads,
        let_go_heaps_mb = heaps,
        "PC memory: free, held by the layer, and released under pressure since the last line (estimates)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn both(n: u64) -> Option<(u64, u64)> {
        Some((n, n))
    }

    const fn ram_only(physical: u64) -> Option<(u64, u64)> {
        Some((40 * GIB, physical))
    }

    #[test]
    fn the_driver_cache_goes_first_and_the_rest_only_if_ram_stays_low() {
        let mut relief = Relief::default();
        assert!(!relief.step(false, both(8 * GIB), || panic!("RAM is not low")));
        for _ in 0..HEAD_START {
            assert!(!relief.step(true, ram_only(3 * GIB / 2), || true));
        }
        assert!(relief.step(true, ram_only(3 * GIB / 2), || false));
        assert!(!relief.step(false, both(4 * GIB), || panic!("RAM is not low")));
        assert!(!relief.step(true, ram_only(3 * GIB / 2), || true));
    }

    #[test]
    fn nothing_waits_without_a_driver_cache_or_when_critical() {
        let mut relief = Relief::default();
        assert!(relief.step(true, ram_only(3 * GIB / 2), || false));
        let mut relief = Relief::default();
        assert!(relief.step(true, ram_only(CRITICAL - 1), || true));
        let mut relief = Relief::default();
        assert!(relief.step(true, Some((CRITICAL - 1, 8 * GIB)), || true));
    }

    #[test]
    fn short_commit_waits_for_no_file_pages() {
        for commit in [CRITICAL, 2 * GIB - 1, COMMIT_SHORT - 1] {
            assert!(Relief::default().step(true, Some((commit, 3 * GIB / 2)), || true), "{commit}");
        }
        assert!(Relief::default().step(true, None, || true), "not known to be free");
        let mut relief = Relief::default();
        assert!(!relief.step(true, Some((COMMIT_SHORT, 3 * GIB / 2)), || true));
        assert!(relief.step(true, Some((COMMIT_SHORT - 1, 3 * GIB / 2)), || false));
    }

    #[test]
    fn levels_do_not_flap_at_the_critical_threshold() {
        assert_eq!(level(Level::Normal, true, both(CRITICAL)), Level::Low);
        assert_eq!(level(Level::Low, true, both(CRITICAL - 1)), Level::Critical);
        assert_eq!(level(Level::Critical, true, both(CRITICAL_OVER - 1)), Level::Critical);
        assert_eq!(level(Level::Critical, true, both(CRITICAL_OVER)), Level::Low);
        assert_eq!(level(Level::Critical, true, None), Level::Critical);
        assert_eq!(level(Level::Normal, true, None), Level::Low);
        assert_eq!(level(Level::Critical, false, both(0)), Level::Normal);
    }

    #[test]
    fn a_change_is_said_once_and_a_hovering_level_not_every_second() {
        let mut said = Said::default();
        assert!(!said.due(Level::Normal, false, 0));
        assert!(said.due(Level::Low, false, 1_000));
        assert!(!said.due(Level::Low, false, 600_000));
        assert!(said.due(Level::Critical, true, 601_000));
        assert!(!said.due(Level::Low, true, 602_000));
        assert!(!said.due(Level::Critical, false, 611_000), "back at the level last said");
        assert!(said.due(Level::Normal, false, 611_000));
        assert!(!said.due(Level::Normal, true, 670_999));
        assert!(said.due(Level::Normal, true, 671_000));
    }
}
