//! Cost-aware work fan-out scheduling (`LARP_WIDE_SMALL`, default on): avoids
//! waking worker threads for tiny copy/refresh batches whose overhead exceeds
//! inline execution on the calling thread.

/// Threshold below which batches run inline on the calling thread (60 us).
pub(crate) const THRESHOLD_NS: u64 = 60_000;
/// Work per worker thread woken above `THRESHOLD_NS` (60 us).
pub(crate) const SHARE_NS: u64 = 60_000;

const SPAN_NS: u64 = 10_000;
const SPAN_PS: u64 = 100;
const PIECE_NS: u64 = SPAN_NS;
const COPY_PS: u64 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Work(pub(crate) u64);

fn weigh(count: usize, ns: u64, bytes: usize, ps: u64) -> u64 {
    (count as u64)
        .saturating_mul(ns)
        .saturating_add((bytes as u64).saturating_mul(ps) / 1000)
}

impl Work {
    pub(crate) fn refreshes(count: usize, bytes: usize) -> Work {
        Work(weigh(count, SPAN_NS, bytes, SPAN_PS))
    }

    pub(crate) fn bytes(count: usize, bytes: usize) -> Work {
        Work(weigh(count, PIECE_NS, bytes, COPY_PS))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Plan {
    Here,
    Wake(usize),
}

pub(crate) fn plan(small: bool, work: Work, jobs: usize, threads: usize) -> Plan {
    if jobs < 2 {
        return Plan::Here;
    }
    let most = (jobs - 1).min(threads);
    if !small {
        return Plan::Wake(most);
    }
    if work.0 < THRESHOLD_NS {
        Plan::Here
    } else {
        Plan::Wake(((work.0 / SHARE_NS) as usize).clamp(1, most.max(1)))
    }
}

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = !std::env::var("LARP_WIDE_SMALL")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        tracing::info!(
            on,
            threshold_us = THRESHOLD_NS / 1000,
            share_us = SHARE_NS / 1000,
            "work fan-out: small batches execute inline (LARP_WIDE_SMALL)"
        );
        on
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_batches_stay_inline_and_large_scale_proportionally() {
        assert_eq!(plan(true, Work::refreshes(4, 4 * 4096), 4, 4), Plan::Here);
        assert_eq!(plan(true, Work::bytes(2, 256 << 10), 2, 4), Plan::Here);
        assert_ne!(plan(true, Work::bytes(2, 1 << 20), 2, 4), Plan::Here);
        assert_eq!(plan(true, Work::refreshes(60, 60 << 12), 60, 4), Plan::Wake(4));
        assert_eq!(plan(false, Work::refreshes(4, 4096), 4, 4), Plan::Wake(3));
    }
}
