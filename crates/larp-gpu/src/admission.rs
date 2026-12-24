//! Pre-driver byte accounting for committed GPU/host buffer and dedicated heap
//! allocations (`Host`, `shadow`, `staging`, `ownedslab`, `texheap`).
//!
//! D3D12 `CreateCommittedResource*` and `CreateHeap` only register bytes with
//! `crate::hostmem` after driver completion, leaving a race window where
//! concurrent allocations overshoot DXGI budgets before the next sample.
//!
//! Lock order: `cardmem::LOOK` -> `admission::TRACKER`. `TRACKER` is strictly a
//! leaf lock: never acquires another lock and is never held across D3D12 or
//! DXGI calls.

use std::sync::Mutex;

use crate::hostmem::Place;

pub(crate) const COMMITTED_BUFFER_ALIGN: u64 = 64 << 10;

pub(crate) fn committed_buffer_bytes(size: u64) -> Option<u64> {
    size.max(1).checked_next_multiple_of(COMMITTED_BUFFER_ALIGN)
}

const fn segment_index(place: Place) -> usize {
    match place {
        Place::Card => 0,
        Place::Pc => 1,
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct Segment {
    in_flight: u64,
    committed_since_sample: u64,
    committed_during_sample: u64,
}

const EMPTY_SEGMENT: Segment = Segment {
    in_flight: 0,
    committed_since_sample: 0,
    committed_during_sample: 0,
};

struct State {
    segments: [Segment; 2],
    active_samples: u32,
    sample_gen: u64,
}

#[must_use]
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) enum ReserveAttempt<'a> {
    Reserved(Reservation<'a>),
    OverBudget,
    StaleLook,
}

#[must_use = "committed-allocation reservation rolls back on drop unless commit() is called"]
pub(crate) struct Reservation<'a> {
    tracker: &'a Tracker,
    place: Place,
    bytes: u64,
    committed: bool,
}

impl std::fmt::Debug for Reservation<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reservation")
            .field("place", &self.place)
            .field("bytes", &self.bytes)
            .field("committed", &self.committed)
            .finish()
    }
}

impl Reservation<'_> {
    #[allow(dead_code)]
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    #[allow(dead_code)]
    pub(crate) fn place(&self) -> Place {
        self.place
    }

    #[allow(dead_code)]
    pub(crate) fn commit(mut self) {
        if self.committed || self.bytes == 0 {
            self.committed = true;
            return;
        }
        let bytes = self.bytes;
        let place = self.place;
        self.committed = true;
        self.tracker.with_state(|state| {
            let seg = &mut state.segments[segment_index(place)];
            debug_assert!(
                seg.in_flight >= bytes,
                "in-flight bytes ({}) must cover committed reservation ({bytes})",
                seg.in_flight
            );
            seg.in_flight = seg.in_flight.saturating_sub(bytes);
            seg.committed_since_sample = seg.committed_since_sample.saturating_add(bytes);
            if state.active_samples > 0 {
                seg.committed_during_sample = seg.committed_during_sample.saturating_add(bytes);
            }
        });
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if self.committed || self.bytes == 0 {
            return;
        }
        let bytes = self.bytes;
        let place = self.place;
        self.bytes = 0;
        self.tracker.with_state(|state| {
            let seg = &mut state.segments[segment_index(place)];
            debug_assert!(
                seg.in_flight >= bytes,
                "in-flight bytes ({}) must cover rolled-back reservation ({bytes})",
                seg.in_flight
            );
            seg.in_flight = seg.in_flight.saturating_sub(bytes);
        });
    }
}

#[must_use = "sample guard must finish or drop to release active sample state"]
pub(crate) struct SampleGuard<'a> {
    tracker: &'a Tracker,
    active: bool,
}

impl SampleGuard<'_> {
    pub(crate) fn finish(mut self, succeeded: bool) -> u64 {
        self.finish_inner(succeeded)
    }

    fn finish_inner(&mut self, succeeded: bool) -> u64 {
        self.tracker.with_state(|state| {
            if !self.active {
                return state.sample_gen;
            }
            self.active = false;
            debug_assert!(state.active_samples > 0);
            state.active_samples = state.active_samples.saturating_sub(1);
            if state.active_samples == 0 {
                if succeeded {
                    for seg in &mut state.segments {
                        seg.committed_since_sample = seg.committed_during_sample;
                        seg.committed_during_sample = 0;
                    }
                    state.sample_gen = state.sample_gen.wrapping_add(1);
                } else {
                    for seg in &mut state.segments {
                        seg.committed_during_sample = 0;
                    }
                }
            }
            state.sample_gen
        })
    }
}

impl Drop for SampleGuard<'_> {
    fn drop(&mut self) {
        if self.active {
            let _ = self.finish_inner(false);
        }
    }
}

pub(crate) struct Tracker {
    inner: Mutex<State>,
}

impl Tracker {
    pub(crate) const fn new() -> Self {
        Self {
            inner: Mutex::new(State {
                segments: [EMPTY_SEGMENT; 2],
                active_samples: 0,
                sample_gen: 0,
            }),
        }
    }

    fn with_state<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let mut guard = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut guard)
    }

    pub(crate) fn begin_unconditional(&self, place: Place, bytes: u64) -> Option<Reservation<'_>> {
        self.with_state(|state| {
            let seg = &mut state.segments[segment_index(place)];
            let next = seg.in_flight.checked_add(bytes)?;
            seg.in_flight = next;
            Some(Reservation {
                tracker: self,
                place,
                bytes,
                committed: false,
            })
        })
    }

    pub(crate) fn begin_committed_buffer(&self, place: Place, size: u64) -> Option<Reservation<'_>> {
        let bytes = committed_buffer_bytes(size)?;
        self.begin_unconditional(place, bytes)
    }

    #[allow(dead_code)]
    pub(crate) fn try_reserve_card_with(
        &self,
        expected_sample_gen: u64,
        base_used: Option<u64>,
        placed_bytes: u64,
        bytes: u64,
        allow: impl FnOnce(u64, u64, u64) -> bool,
    ) -> ReserveAttempt<'_> {
        self.with_state(|state| {
            if state.sample_gen != expected_sample_gen {
                return ReserveAttempt::StaleLook;
            }
            let card = state.segments[segment_index(Place::Card)];
            let pc = state.segments[segment_index(Place::Pc)];
            let Some(new_in_flight) = card.in_flight.checked_add(bytes) else {
                return ReserveAttempt::OverBudget;
            };
            if let Some(used) = base_used {
                let Some(pending_card) = card.in_flight.checked_add(card.committed_since_sample) else {
                    return ReserveAttempt::OverBudget;
                };
                let pending_pc = pc.in_flight.saturating_add(pc.committed_since_sample);
                let Some(used_before) = used
                    .checked_add(pending_card)
                    .and_then(|u| u.checked_add(placed_bytes))
                else {
                    return ReserveAttempt::OverBudget;
                };
                if !allow(used_before, pending_pc, bytes) {
                    return ReserveAttempt::OverBudget;
                }
            }
            state.segments[segment_index(Place::Card)].in_flight = new_in_flight;
            ReserveAttempt::Reserved(Reservation {
                tracker: self,
                place: Place::Card,
                bytes,
                committed: false,
            })
        })
    }

    pub(crate) fn begin_sample(&self) -> SampleGuard<'_> {
        let active = self.with_state(|state| {
            let Some(next) = state.active_samples.checked_add(1) else {
                return false;
            };
            if state.active_samples == 0 {
                for seg in &mut state.segments {
                    seg.committed_during_sample = 0;
                }
            }
            state.active_samples = next;
            true
        });
        SampleGuard { tracker: self, active }
    }

    pub(crate) fn pending_bytes(&self, place: Place) -> u64 {
        self.with_state(|state| {
            let seg = state.segments[segment_index(place)];
            seg.in_flight.saturating_add(seg.committed_since_sample)
        })
    }

    pub(crate) fn sample_gen(&self) -> u64 {
        self.with_state(|state| state.sample_gen)
    }
}

static TRACKER: Tracker = Tracker::new();

#[allow(dead_code)]
pub(crate) fn begin_unconditional(place: Place, bytes: u64) -> Option<Reservation<'static>> {
    TRACKER.begin_unconditional(place, bytes)
}

#[allow(dead_code)]
pub(crate) fn begin_committed_buffer(place: Place, size: u64) -> Option<Reservation<'static>> {
    TRACKER.begin_committed_buffer(place, size)
}

pub(crate) fn begin_sample() -> SampleGuard<'static> {
    TRACKER.begin_sample()
}

#[allow(dead_code)]
pub(crate) fn pending_bytes(place: Place) -> u64 {
    TRACKER.pending_bytes(place)
}

#[allow(dead_code)]
pub(crate) fn sample_gen() -> u64 {
    TRACKER.sample_gen()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_reservation_rolls_back_while_committed_persists_until_sample() {
        let t = Tracker::new();
        let g = t.sample_gen();
        {
            let _dropped = t.begin_committed_buffer(Place::Card, 4096).unwrap();
            assert_eq!(t.pending_bytes(Place::Card), COMMITTED_BUFFER_ALIGN);
        }
        assert_eq!(t.pending_bytes(Place::Card), 0);

        let committed = t.begin_committed_buffer(Place::Card, 4096).unwrap();
        committed.commit();
        assert_eq!(t.pending_bytes(Place::Card), COMMITTED_BUFFER_ALIGN);

        let sg = t.begin_sample();
        let concurrent = t.begin_committed_buffer(Place::Card, 4096).unwrap();
        concurrent.commit();
        let next_g = sg.finish(true);
        assert_eq!(next_g, g.wrapping_add(1));
        assert_eq!(t.pending_bytes(Place::Card), COMMITTED_BUFFER_ALIGN);
    }
}
