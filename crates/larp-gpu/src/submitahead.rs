//! Opt-in `LARP_SUBMIT_AHEAD=1`: offloads the title's queue submissions and
//! subsequent queue `Signal`/`Wait` calls onto a dedicated layer thread
//! (`larp-submit-ahead`), preserving strict call order while letting the
//! title's `ExecuteCommandLists` return as soon as host-side command lists are
//! detached.
//!
//! Disabled automatically when `LARP_GPU_TIMING` is enabled (no late flights).
//! Logs a periodic summary line alongside the frame line ([`line`]).

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Maximum queued calls before the title thread waits for room (counted).
const MOST_QUEUED: usize = 128;
/// Maximum consecutive queued calls coalesced per worker take when WDDM batching is on.
const CALL_GROUP_MOST: usize = MOST_QUEUED;
/// Brief spin window before parking on empty queue or drain wait to avoid Win32 wakeup latency.
const IDLE_SPIN: Duration = Duration::from_micros(100);
const DRAIN_SPIN: Duration = Duration::from_micros(50);

fn opted_value(v: &str) -> bool {
    let v = v.trim();
    v == "1" || v.eq_ignore_ascii_case("on") || v.eq_ignore_ascii_case("true")
}

/// Whether `LARP_SUBMIT_AHEAD=1` is active (opt-in, default off unless enabled).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if !std::env::var("LARP_SUBMIT_AHEAD").is_ok_and(|v| opted_value(&v)) {
            return false;
        }
        if !crate::host::late() {
            tracing::warn!(
                "submit ahead (LARP_SUBMIT_AHEAD): requires late submission, and LARP_GPU_TIMING is set; off"
            );
            return false;
        }
        tracing::info!(
            "submit ahead (LARP_SUBMIT_AHEAD=1): title queue calls run in order on larp-submit-ahead; \
             ExecuteCommandLists returns once host lists are detached"
        );
        true
    })
}

/// A call queued for `larp-submit-ahead`.
enum Work {
    /// A detached title submission.
    Lists(crate::queue::Ahead),
    /// Allocation-free queue `Signal` or `Wait`.
    Fence(crate::queue::FenceCall),
    #[cfg(test)]
    Call(Box<dyn FnOnce() + Send>),
}

/// Pending calls in FIFO order, plus monotonic pushed/done counters and waiter flags.
struct Line {
    queue: VecDeque<(Work, Instant)>,
    pushed: u64,
    done: u64,
    parked: bool,
    blocked_producers: usize,
    blocked_drains: usize,
}

static LINE: Mutex<Line> = Mutex::new(Line {
    queue: VecDeque::new(),
    pushed: 0,
    done: 0,
    parked: false,
    blocked_producers: 0,
    blocked_drains: 0,
});
static GIVEN: Condvar = Condvar::new();
static ROOM: Condvar = Condvar::new();
static RAN: Condvar = Condvar::new();

static PUSHED: AtomicU64 = AtomicU64::new(0);
static DONE: AtomicU64 = AtomicU64::new(0);
static DRAIN_AT: AtomicU64 = AtomicU64::new(0);
static OUTSTANDING: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static WORKER: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn on_worker() -> bool {
    WORKER.get()
}

#[allow(dead_code)]
pub(crate) fn outstanding() -> u64 {
    OUTSTANDING.load(Relaxed)
}

fn lock() -> std::sync::MutexGuard<'static, Line> {
    LINE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn busy() -> bool {
    on() && PUSHED.load(Acquire) != DONE.load(Acquire)
}

#[derive(Clone, Copy)]
pub(crate) enum Drain {
    Present = 0,
    Fence = 1,
    Release = 2,
    Other = 3,
}

const CALLS: usize = 0;
const LISTS: usize = 1;
const OTHER: usize = 2;
const TAKE_US: usize = 3;
const RUN_US: usize = 4;
const DELAY_US: usize = 5;
const DELAY_MOST_US: usize = 6;
const QUEUED_MOST: usize = 7;
const FULL: usize = 8;
const FULL_US: usize = 9;
const RUNS: usize = 10;
const DRAINS: usize = 11;
const LATE: usize = DRAINS + 8;
const N: usize = LATE + 1;

const LATE_US: u64 = 8_000;

static STATS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];

fn add(i: usize, n: u64) {
    STATS[i].fetch_add(n, Relaxed);
}

fn started() -> bool {
    static STARTED: OnceLock<bool> = OnceLock::new();
    *STARTED.get_or_init(|| match std::thread::Builder::new().name("larp-submit-ahead".into()).spawn(worker) {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!(error = %e, "submit ahead (LARP_SUBMIT_AHEAD): failed to spawn worker thread; running inline");
            false
        }
    })
}

fn effective_queue_cap() -> usize {
    let sys = crate::cardmem::figures().map_or(0, |f| f.system);
    let tier = crate::cardmem::trim::tier_level();
    crate::vendor::submit_queue_cap(crate::cardmem::observed_vendor(), sys, tier)
        .unwrap_or(MOST_QUEUED)
}

fn push(work: Work) {
    if !started() {
        run(work);
        return;
    }
    let cap = effective_queue_cap();
    let mut line = lock();
    if line.queue.len() >= cap {
        let began = Instant::now();
        line.blocked_producers += 1;
        while line.queue.len() >= effective_queue_cap() {
            line = ROOM.wait(line).unwrap_or_else(|e| e.into_inner());
        }
        line.blocked_producers -= 1;
        add(FULL, 1);
        add(FULL_US, began.elapsed().as_micros() as u64);
    }
    line.queue.push_back((work, Instant::now()));
    line.pushed += 1;
    let queued = line.queue.len() as u64;
    PUSHED.store(line.pushed, Release);
    OUTSTANDING.store(line.pushed.saturating_sub(line.done), Relaxed);
    let wake_worker = std::mem::replace(&mut line.parked, false);
    STATS[QUEUED_MOST].fetch_max(queued, Relaxed);
    drop(line);
    if wake_worker {
        GIVEN.notify_one();
    }
}

pub(crate) fn push_lists(ahead: crate::queue::Ahead, began: Instant) {
    add(CALLS, 1);
    add(LISTS, ahead.lists() as u64);
    push(Work::Lists(ahead));
    add(TAKE_US, began.elapsed().as_micros() as u64);
}

pub(crate) fn push_fence(call: crate::queue::FenceCall) {
    add(OTHER, 1);
    push(Work::Fence(call));
}

#[cfg(test)]
pub(crate) fn push_call(call: impl FnOnce() + Send + 'static) {
    add(OTHER, 1);
    push(Work::Call(Box::new(call)));
}

pub(crate) fn drain(why: Drain) {
    if !busy() || WORKER.get() {
        return;
    }
    wait_all(why);
}

fn spin_until(limit: Duration, mut ready: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    while !ready() {
        if Instant::now() >= deadline {
            return false;
        }
        std::hint::spin_loop();
    }
    true
}

fn wait_all(why: Drain) {
    let began = Instant::now();
    let target = PUSHED.load(Acquire);
    DRAIN_AT.fetch_max(target, Release);
    if !spin_until(DRAIN_SPIN, || DONE.load(Acquire) >= target) {
        let mut line = lock();
        let exact = line.pushed;
        DRAIN_AT.fetch_max(exact, Release);
        if line.done < exact {
            line.blocked_drains += 1;
            while line.done < exact {
                line = RAN.wait(line).unwrap_or_else(|e| e.into_inner());
            }
            line.blocked_drains -= 1;
        }
    }
    add(DRAINS + 2 * why as usize, 1);
    add(DRAINS + 2 * why as usize + 1, began.elapsed().as_micros() as u64);
}

fn run(work: Work) {
    match work {
        Work::Lists(ahead) => ahead.run(),
        Work::Fence(call) => call.run(),
        #[cfg(test)]
        Work::Call(call) => call(),
    }
}

fn take_group(queue: &mut VecDeque<(Work, Instant)>, batch: bool, out: &mut Vec<(Work, Instant)>) {
    out.clear();
    if !batch {
        if let Some(item) = queue.pop_front() {
            out.push(item);
        }
        return;
    }
    let count = queue.len().min(CALL_GROUP_MOST);
    out.extend(queue.drain(..count));
}

fn boost() {
    crate::host::frame_thread();
    crate::host::disable_thread_power_throttling();
    // SAFETY: GetCurrentThread returns a valid pseudo-handle for this thread.
    unsafe {
        use windows::Win32::System::Threading::*;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

fn finish_batch(done_inc: u64) {
    if done_inc == 0 {
        return;
    }
    let (wake_room, wake_drains) = {
        let mut line = lock();
        line.done += done_inc;
        DONE.store(line.done, Release);
        OUTSTANDING.store(line.pushed.saturating_sub(line.done), Relaxed);
        (line.blocked_producers > 0, line.blocked_drains > 0)
    };
    if wake_room {
        ROOM.notify_all();
    }
    if wake_drains {
        RAN.notify_all();
    }
}

/// Worker loop for `larp-submit-ahead`: executes queued calls in strict FIFO order.
fn worker() {
    WORKER.set(true);
    boost();
    let batch = crate::perf_flags::wddm_batch();
    let mut group: Vec<(Work, Instant)> = Vec::with_capacity(if batch { 32 } else { 1 });
    loop {
        let mut done_base = {
            let mut line = lock();
            if line.queue.is_empty() {
                drop(line);
                let woke_by_spin = spin_until(IDLE_SPIN, || PUSHED.load(Acquire) != DONE.load(Acquire));
                line = lock();
                if line.queue.is_empty() && !woke_by_spin {
                    while line.queue.is_empty() {
                        line.parked = true;
                        line = GIVEN.wait(line).unwrap_or_else(|e| e.into_inner());
                    }
                    line.parked = false;
                }
            }
            take_group(&mut line.queue, batch, &mut group);
            line.done
        };
        if group.is_empty() {
            continue;
        }
        let mut completed_since_publish = 0u64;
        for (work, at) in group.drain(..) {
            let delay = at.elapsed().as_micros() as u64;
            add(RUNS, 1);
            add(DELAY_US, delay);
            STATS[DELAY_MOST_US].fetch_max(delay, Relaxed);
            if delay > LATE_US {
                add(LATE, 1);
            }
            let began = Instant::now();
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(work))).is_err() {
                tracing::error!("submit ahead (LARP_SUBMIT_AHEAD): a queued title call panicked on larp-submit-ahead; aborting");
                std::process::abort();
            }
            add(RUN_US, began.elapsed().as_micros() as u64);
            completed_since_publish += 1;
            done_base += 1;
            if DRAIN_AT.load(Acquire) >= done_base {
                finish_batch(completed_since_publish);
                completed_since_publish = 0;
            }
        }
        finish_batch(completed_since_publish);
    }
}

/// Logs per-frame `LARP_SUBMIT_AHEAD` telemetry alongside the periodic frame line.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let s: [u64; N] = std::array::from_fn(|i| STATS[i].swap(0, Relaxed));
    let per = |v: u64| v as f64 / frames;
    let ms = |us: u64| us as f64 / 1e3 / frames;
    let runs = s[RUNS].max(1);
    let drain = |d: Drain| (per(s[DRAINS + 2 * d as usize]), ms(s[DRAINS + 2 * d as usize + 1]));
    let (present, fence, release, other) =
        (drain(Drain::Present), drain(Drain::Fence), drain(Drain::Release), drain(Drain::Other));
    tracing::info!(
        "submit ahead (LARP_SUBMIT_AHEAD), a frame over {frames:.0} frames: {:.1} title submissions ({:.1} lists) \
         and {:.1} signals and waits behind them; on the title's threads {:.3} ms taking the lists, {:.3} ms waiting \
         at present ({:.1}), {:.3} at a fence ({:.1}), {:.3} at queue release ({:.1}), {:.3} elsewhere ({:.1}), \
         {:.3} for room in a full line ({:.1}); on larp-submit-ahead {:.3} ms running them, begun {:.3} ms after \
         enqueue on average and {:.3} at most, {} runs over 8 ms late; at most {} calls waiting",
        per(s[CALLS]),
        per(s[LISTS]),
        per(s[OTHER]),
        ms(s[TAKE_US]),
        present.1,
        present.0,
        fence.1,
        fence.0,
        release.1,
        release.0,
        other.1,
        other.0,
        ms(s[FULL_US]),
        per(s[FULL]),
        ms(s[RUN_US]),
        s[DELAY_US] as f64 / 1e3 / runs as f64,
        s[DELAY_MOST_US] as f64 / 1e3,
        s[LATE],
        s[QUEUED_MOST],
    );
}

#[cfg(test)]
mod tests {
    use super::{Drain, Work, opted_value, push, wait_all};
    use std::sync::{Arc, Mutex};

    #[test]
    fn opt_in_parsing_accepts_expected_values() {
        assert!(opted_value("1"));
        assert!(opted_value(" 1 "));
        assert!(opted_value("on"));
        assert!(opted_value("ON"));
        assert!(opted_value("true"));
        assert!(!opted_value("0"));
        assert!(!opted_value("off"));
        assert!(!opted_value("false"));
        assert!(!opted_value(""));
        assert!(!opted_value("2"));
    }

    #[test]
    fn calls_run_in_order_and_a_drain_waits_for_them() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        for i in 0..200u32 {
            let seen = Arc::clone(&seen);
            push(Work::Call(Box::new(move || {
                if i % 50 == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                seen.lock().unwrap().push(i);
            })));
        }
        wait_all(Drain::Other);
        assert_eq!(*seen.lock().unwrap(), (0..200).collect::<Vec<_>>());
    }
}
