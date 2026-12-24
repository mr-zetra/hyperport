//! Retries descriptor bindings that exhaust dynamic slots instead of dropping
//! draws while in-flight lists on the card are retiring slots (`LARP_DESC_WAIT_MS`,
//! default `100` ms).

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const LOOK: Duration = Duration::from_millis(1);
const QUIET: Duration = Duration::from_millis(4);

thread_local! {
    static SHORT: Cell<bool> = const { Cell::new(false) };
}

/// Marks that the current thread's bind failed due to exhausted dynamic slots.
pub(super) fn note_short() {
    SHORT.set(true);
}

#[allow(dead_code)]
pub(crate) fn short() -> bool {
    SHORT.get()
}

/// Consumes whether the just-failed bind was short of dynamic slots.
pub(crate) fn take_short() -> bool {
    SHORT.take()
}

fn most() -> Duration {
    static MOST: OnceLock<Duration> = OnceLock::new();
    *MOST.get_or_init(|| most_from(std::env::var("LARP_DESC_WAIT_MS").ok().as_deref()))
}

fn most_from(text: Option<&str>) -> Duration {
    Duration::from_millis(text.and_then(|t| t.trim().parse().ok()).unwrap_or(100).min(1000))
}

#[derive(Default)]
struct State {
    given: u64,
    served: u64,
    empty: bool,
    not_before: Option<Instant>,
}

struct Room {
    listening: AtomicU32,
    state: Mutex<State>,
    came: Condvar,
}

impl Room {
    const fn new() -> Self {
        let state = State { given: 0, served: 0, empty: false, not_before: None };
        Self { listening: AtomicU32::new(0), state: Mutex::new(state), came: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[inline]
    fn given(&self) {
        if self.listening.load(SeqCst) != 0 {
            self.tell();
        }
    }

    #[cold]
    fn tell(&self) {
        let mut state = self.lock();
        state.given += 1;
        if std::mem::take(&mut state.empty) {
            self.listening.fetch_sub(1, SeqCst);
        }
        drop(state);
        self.came.notify_all();
    }

    fn again(&self, most: Duration, on_card: impl Fn() -> bool, mut bind: impl FnMut() -> Option<bool>) -> Option<bool> {
        let began = Instant::now();
        let served = {
            let state = self.lock();
            if most.is_zero() || state.empty || state.not_before.is_some_and(|at| began < at) {
                return None;
            }
            state.served
        };
        let mut quiet = None;
        loop {
            if on_card() {
                quiet = None;
            } else {
                quiet.get_or_insert_with(Instant::now);
            }
            self.listening.fetch_add(1, SeqCst);
            let state = self.lock();
            let seen = state.given;
            let (state, _) = self
                .came
                .wait_timeout_while(state, LOOK, |s| s.given == seen)
                .unwrap_or_else(|e| e.into_inner());
            if state.given != seen {
                quiet = None;
            }
            drop(state);
            self.listening.fetch_sub(1, SeqCst);
            let ended = bind();
            let mut state = self.lock();
            if ended.is_some() {
                state.served += 1;
                return ended;
            }
            if quiet.is_some_and(|since: Instant| since.elapsed() >= QUIET) {
                if !std::mem::replace(&mut state.empty, true) {
                    self.listening.fetch_add(1, SeqCst);
                }
                return None;
            }
            let waited = began.elapsed();
            if waited >= most {
                if state.served == served {
                    state.not_before = Some(Instant::now() + 20 * waited);
                }
                return None;
            }
        }
    }
}

static ROOM: Room = Room::new();

/// Signals that dynamic descriptor slots have been returned.
#[inline]
pub(crate) fn given() {
    ROOM.given();
}

/// Retries a bind that failed due to dynamic descriptor exhaustion until slots return
/// or the timeout expires.
#[cold]
pub(crate) fn again(bind: impl FnMut() -> Option<bool>) -> bool {
    static STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    let _zone = larp_tracy::zone!("tables: wait for free dynamic slots");
    let began = Instant::now();
    let ended = ROOM.again(most(), crate::host::flights_left, bind);
    let us = began.elapsed().as_micros() as u64;
    let all = STATS[1].fetch_add(us, Relaxed) + us;
    let longest = STATS[2].fetch_max(us, Relaxed).max(us);
    if ended.is_some() {
        let waited = STATS[0].fetch_add(1, Relaxed) + 1;
        if waited.is_power_of_two() {
            tracing::info!(
                waited,
                all_ms = all / 1000,
                longest_ms = longest / 1000,
                "dynamic descriptor slots: draws waited for card retirements (LARP_DESC_WAIT_MS)"
            );
        }
    } else {
        let dropped = STATS[3].fetch_add(1, Relaxed) + 1;
        if dropped.is_power_of_two() {
            tracing::warn!(dropped, all_ms = all / 1000, "draw: dropped, no free dynamic descriptor slots");
        }
    }
    ended.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOST: Duration = Duration::from_secs(20);

    #[test]
    fn a_bind_is_made_again_as_soon_as_slots_come_back() {
        let room = Room::new();
        let free = AtomicU32::new(0);
        std::thread::scope(|s| {
            s.spawn(|| {
                while room.listening.load(SeqCst) == 0 {
                    std::thread::yield_now();
                }
                free.store(48, SeqCst);
                room.given();
            });
            let bound = room.again(MOST, || true, || (free.load(SeqCst) >= 42).then_some(true));
            assert_eq!(bound, Some(true));
        });
        assert_eq!(room.listening.load(SeqCst), 0);
        assert_eq!(room.again(MOST, || true, || Some(false)), Some(false));
    }

    #[test]
    fn with_nothing_on_the_card_none_waits_until_slots_come_back() {
        let room = Room::new();
        let tries = Cell::new(0);
        let wait = || {
            room.again(MOST, || false, || {
                tries.set(tries.get() + 1);
                None
            })
        };
        assert_eq!(wait(), None);
        let made = tries.replace(0);
        assert!(made >= 1);
        assert_eq!((wait(), tries.get()), (None, 0));
        room.given();
        assert_eq!(room.listening.load(SeqCst), 0);
        assert_eq!(room.again(MOST, || false, || Some(true)), Some(true));
    }

    #[test]
    fn waits_in_vain_end_and_are_a_small_part_of_the_time() {
        let room = Room::new();
        let most = Duration::from_millis(30);
        let began = Instant::now();
        assert_eq!(room.again(most, || true, || None), None);
        assert!(began.elapsed() >= most);
        for _ in 0..1000 {
            assert_eq!(room.again(most, || true, || panic!("made again")), None);
        }
        assert!(room.lock().not_before.is_some_and(|at| at >= began + 20 * most));
        assert_eq!(Room::new().again(Duration::ZERO, || true, || panic!("made again")), None);
    }

    #[test]
    fn the_switch_is_a_number_of_milliseconds() {
        for (text, ms) in [(None, 100), (Some("0"), 0), (Some(" 40 "), 40), (Some("x"), 100), (Some("99999"), 1000)] {
            assert_eq!(most_from(text), Duration::from_millis(ms), "{text:?}");
        }
    }

    #[test]
    fn being_short_is_told_once() {
        assert!(!short() && !take_short());
        note_short();
        assert!(short() && take_short());
        assert!(!short() && !take_short());
    }
}
