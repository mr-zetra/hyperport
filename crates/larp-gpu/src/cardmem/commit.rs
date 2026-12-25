//! OS / D3D12 commit-refusal (`E_OUTOFMEMORY`) emergency reclaim and single
//! retry (`LARP_COMMIT_GIVE_BACK`, default on).

use std::cell::Cell;
use std::ffi::OsStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::HRESULT;

const HR_E_OUTOFMEMORY: i32 = 0x8007_000E_u32 as i32;
const HR_NOT_ENOUGH_MEMORY: i32 = 0x8007_0008_u32 as i32;
const HR_COMMITMENT_LIMIT: i32 = 0x8007_05AF_u32 as i32;

pub(crate) fn parse_give_back_enabled(value: Option<&OsStr>) -> bool {
    !value.and_then(OsStr::to_str).is_some_and(|v| {
        matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
    })
}

pub(crate) fn give_back_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = parse_give_back_enabled(std::env::var_os("LARP_COMMIT_GIVE_BACK").as_deref());
        tracing::info!(
            on,
            "card memory: OS/D3D12 commit-refusal reclaim + single retry (LARP_COMMIT_GIVE_BACK)"
        );
        on
    })
}

#[inline]
pub(crate) fn is_oom_hresult(hr: HRESULT) -> bool {
    matches!(hr.0, HR_E_OUTOFMEMORY | HR_NOT_ENOUGH_MEMORY | HR_COMMITMENT_LIMIT)
}

thread_local! {
    static GIVING: Cell<bool> = const { Cell::new(false) };
}

struct GivingGuard;

impl GivingGuard {
    fn try_enter() -> Option<Self> {
        GIVING.with(|g| if g.replace(true) { None } else { Some(Self) })
    }
}

impl Drop for GivingGuard {
    fn drop(&mut self) {
        GIVING.with(|g| g.set(false));
    }
}

static COMMIT_REFUSED: AtomicU64 = AtomicU64::new(0);
static COMMIT_RECOVERED: AtomicU64 = AtomicU64::new(0);
static COMMIT_REFUSED_AGAIN: AtomicU64 = AtomicU64::new(0);
static COMMIT_RECLAIMED_BYTES: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CommitStats {
    pub(crate) refused: u64,
    pub(crate) recovered: u64,
    pub(crate) refused_again: u64,
    pub(crate) reclaimed_bytes: u64,
}

pub(crate) fn stats() -> CommitStats {
    CommitStats {
        refused: COMMIT_REFUSED.load(Ordering::Relaxed),
        recovered: COMMIT_RECOVERED.load(Ordering::Relaxed),
        refused_again: COMMIT_REFUSED_AGAIN.load(Ordering::Relaxed),
        reclaimed_bytes: COMMIT_RECLAIMED_BYTES.load(Ordering::Relaxed),
    }
}

fn log_allowed() -> bool {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if last.is_some_and(|at| at.elapsed() < Duration::from_secs(5)) {
        return false;
    }
    *last = Some(Instant::now());
    true
}

pub(crate) fn reclaim_emergency() -> u64 {
    let Some(_guard) = GivingGuard::try_enter() else {
        return 0;
    };
    let before = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
    crate::card_pool::trim(0);
    super::trim_spill_caches();
    let idle_freed = crate::heaps::trim_idle_card_spare();
    crate::heaps::trim_idle_pc_spares();
    if let Some(f) = super::fresh_figures() {
        crate::mips::trim_cold(f);
    }
    let after = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
    before.saturating_sub(after).saturating_add(idle_freed)
}

pub(crate) fn retry_once_with<T, E>(
    enabled: bool,
    what: &str,
    bytes: u64,
    is_oom: impl Fn(&E) -> bool,
    reclaim: impl FnOnce() -> u64,
    mut attempt: impl FnMut() -> Result<T, E>,
) -> Result<T, E> {
    let err = match attempt() {
        Ok(v) => return Ok(v),
        Err(e) => e,
    };
    if !is_oom(&err) {
        return Err(err);
    }
    COMMIT_REFUSED.fetch_add(1, Ordering::Relaxed);
    super::trim::wake();
    if !enabled || GIVING.with(Cell::get) {
        return Err(err);
    }
    let reclaimed = reclaim();
    match attempt() {
        Ok(v) => {
            COMMIT_RECOVERED.fetch_add(1, Ordering::Relaxed);
            COMMIT_RECLAIMED_BYTES.fetch_add(reclaimed, Ordering::Relaxed);
            if log_allowed() {
                tracing::warn!(
                    what,
                    requested_mb = bytes >> 20,
                    reclaimed_mb = reclaimed >> 20,
                    recovered_total = COMMIT_RECOVERED.load(Ordering::Relaxed),
                    "card memory: D3D12 allocation recovered on single retry after emergency reclaim"
                );
            }
            Ok(v)
        }
        Err(again) => {
            COMMIT_REFUSED_AGAIN.fetch_add(1, Ordering::Relaxed);
            if log_allowed() {
                tracing::warn!(
                    what,
                    requested_mb = bytes >> 20,
                    reclaimed_mb = reclaimed >> 20,
                    refused_again_total = COMMIT_REFUSED_AGAIN.load(Ordering::Relaxed),
                    "card memory: D3D12 allocation still refused after emergency reclaim and single retry"
                );
            }
            Err(again)
        }
    }
}

pub(crate) fn retry_d3d12_oom<T>(
    what: &str,
    bytes: u64,
    attempt: impl FnMut() -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    retry_once_with(
        give_back_on(),
        what,
        bytes,
        |e: &windows::core::Error| is_oom_hresult(e.code()),
        reclaim_emergency,
        attempt,
    )
}

pub(crate) fn summary_line() -> String {
    let s = stats();
    format!(
        "; commit give-back (LARP_COMMIT_GIVE_BACK={}): {} refused, {} recovered ({} MB reclaimed), {} refused again",
        if give_back_on() { "on" } else { "off" },
        s.refused,
        s.recovered,
        s.reclaimed_bytes >> 20,
        s.refused_again,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const OOM: HRESULT = HRESULT(HR_E_OUTOFMEMORY);
    const INVALID: HRESULT = HRESULT(0x8007_0057_u32 as i32);

    #[test]
    fn give_back_defaults_on_and_matches_only_oom() {
        assert!(parse_give_back_enabled(None));
        assert!(!parse_give_back_enabled(Some(OsStr::new("0"))));
        assert!(is_oom_hresult(OOM));
        assert!(is_oom_hresult(HRESULT(HR_NOT_ENOUGH_MEMORY)));
        assert!(is_oom_hresult(HRESULT(HR_COMMITMENT_LIMIT)));
        assert!(!is_oom_hresult(INVALID));
    }

    #[test]
    fn retries_exactly_once_after_one_reclaim() {
        let before = stats();
        let (mut calls, mut reclaims) = (0, 0);
        let got: Result<u32, HRESULT> = retry_once_with(
            true,
            "test",
            4 << 20,
            |&e| is_oom_hresult(e),
            || {
                reclaims += 1;
                8 << 20
            },
            || {
                calls += 1;
                if calls == 1 { Err(OOM) } else { Ok(99) }
            },
        );
        assert_eq!(got, Ok(99));
        assert_eq!(reclaims, 1);
        assert_eq!(stats().recovered - before.recovered, 1);
    }
}
