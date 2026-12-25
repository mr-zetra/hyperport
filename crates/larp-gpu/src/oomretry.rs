//! Retries transient GPU allocation failures after trimming idle VRAM caches.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

const E_OUTOFMEMORY: i32 = 0x8007_000E_u32 as i32;
const ERROR_COMMITMENT_LIMIT_HR: i32 = 0x8007_05AF_u32 as i32;

const RETRY_DELAYS_MS: &[u64] = &[20, 60];

static RETRIES: AtomicU64 = AtomicU64::new(0);
static RECOVERED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !matches!(
            std::env::var("LARP_OOM_RETRY")
                .ok()
                .as_deref()
                .map(str::trim)
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("0" | "false" | "no" | "off")
        );
        on
    })
}

pub(crate) fn is_memory_hr(hr: windows::core::HRESULT) -> bool {
    hr.0 == E_OUTOFMEMORY || hr.0 == ERROR_COMMITMENT_LIMIT_HR
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn counts() -> (u64, u64) {
    (RETRIES.load(Relaxed), RECOVERED.load(Relaxed))
}

/// Runs `make`; if it fails with an OOM/commit HRESULT and `LARP_OOM_RETRY` is
/// active, synchronously trims idle VRAM/copy caches and retries briefly.
pub(crate) fn retry_on_oom<T>(
    what: &'static str,
    make: impl FnMut() -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    retry_on_oom_with(what, make, || {
        crate::cardmem::trim::trim_now_for_spill_recovery();
    })
}

pub(crate) fn retry_on_oom_with<T>(
    what: &'static str,
    mut make: impl FnMut() -> windows::core::Result<T>,
    mut trim: impl FnMut(),
) -> windows::core::Result<T> {
    let first = make();
    if first.is_ok() || !enabled() {
        return first;
    }
    let Err(ref first_err) = first else { return first };
    if !is_memory_hr(first_err.code()) {
        return first;
    }
    for (idx, &delay_ms) in RETRY_DELAYS_MS.iter().enumerate() {
        RETRIES.fetch_add(1, Relaxed);
        trim();
        std::thread::sleep(Duration::from_millis(delay_ms));
        match make() {
            Ok(v) => {
                RECOVERED.fetch_add(1, Relaxed);
                tracing::info!(
                    what,
                    attempt = idx + 1,
                    "gpu allocation recovered after cache reclaim"
                );
                return Ok(v);
            }
            Err(err) if idx + 1 < RETRY_DELAYS_MS.len() && is_memory_hr(err.code()) => continue,
            Err(err) => return Err(err),
        }
    }
    first
}

/// HRESULT-only wrapper for C++ FFI helpers (`larp_d3d12ma_texture`).
pub(crate) fn retry_hresult(
    what: &'static str,
    mut make: impl FnMut() -> windows::core::HRESULT,
) -> windows::core::HRESULT {
    let mut hr = make();
    if hr.is_ok() || !enabled() || !is_memory_hr(hr) {
        return hr;
    }
    for (idx, &delay_ms) in RETRY_DELAYS_MS.iter().enumerate() {
        RETRIES.fetch_add(1, Relaxed);
        crate::cardmem::trim::trim_now_for_spill_recovery();
        std::thread::sleep(Duration::from_millis(delay_ms));
        hr = make();
        if hr.is_ok() {
            RECOVERED.fetch_add(1, Relaxed);
            tracing::info!(what, attempt = idx + 1, "placed texture recovered after cache reclaim");
            return hr;
        }
        if !is_memory_hr(hr) {
            break;
        }
    }
    hr
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn memory_hresults_match_oom_and_commit_limit() {
        assert!(is_memory_hr(windows::core::HRESULT(E_OUTOFMEMORY)));
        assert!(is_memory_hr(windows::core::HRESULT(ERROR_COMMITMENT_LIMIT_HR)));
        assert!(!is_memory_hr(windows::Win32::Foundation::E_INVALIDARG));
    }

    #[test]
    fn retry_recovers_after_transient_oom_and_stops_on_non_oom() {
        let tries = Cell::new(0);
        let trims = Cell::new(0);
        let ok = retry_on_oom_with(
            "test",
            || {
                let n = tries.get();
                tries.set(n + 1);
                if n == 0 {
                    Err(windows::core::Error::from(windows::core::HRESULT(E_OUTOFMEMORY)))
                } else {
                    Ok(42usize)
                }
            },
            || trims.set(trims.get() + 1),
        );
        assert_eq!(ok.unwrap(), 42);
        assert_eq!(tries.get(), 2);
        assert_eq!(trims.get(), 1);

        let non_oom_tries = Cell::new(0);
        let non_oom_trims = Cell::new(0);
        let err = retry_on_oom_with::<usize>(
            "test-invalid",
            || {
                non_oom_tries.set(non_oom_tries.get() + 1);
                Err(windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG))
            },
            || non_oom_trims.set(non_oom_trims.get() + 1),
        );
        assert!(err.is_err());
        assert_eq!(non_oom_tries.get(), 1);
        assert_eq!(non_oom_trims.get(), 0);
    }
}
