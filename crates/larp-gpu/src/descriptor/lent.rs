//! Lends slack slots at the end of the staged descriptor region to promoted
//! descriptor bundles once the list-owned dynamic pool runs low (`LARP_DESC_LEND`,
//! default on), preventing bundle allocation failures and dropped draws in dense
//! scenes.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Slots per loan from the upper end of the staged region (`16,384` slots).
pub(super) const LOAN: u32 = 1 << 14;
/// Maximum number of loans (`163,840` slots).
const LOANS: usize = 10;

/// Held-back single slots (`LARP_DESC_HOLD=N`) for pressure testing.
pub(super) fn held_back(capacity: u32) -> u32 {
    let held = std::env::var("LARP_DESC_HOLD")
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0);
    held.min(capacity.saturating_sub(1 << 12))
}

/// Allocates a bundle's contiguous slots: lent slots first when `low`, else
/// list-owned slots first with lent slots as fallback.
#[inline]
pub(super) fn bundle<T>(low: bool, own: impl FnOnce() -> Option<T>, lent: impl FnOnce() -> Option<T>) -> Option<T> {
    if low { lent().or_else(own) } else { own().or_else(lent) }
}

struct LoanSlots {
    free: u32,
    next: u32,
    words: Box<[u64; (LOAN as usize) / 64]>,
}

impl LoanSlots {
    fn new() -> Self {
        Self {
            free: LOAN,
            next: 0,
            words: Box::new([0u64; (LOAN as usize) / 64]),
        }
    }

    fn alloc(&mut self, n: u32) -> Option<u32> {
        let count = n as usize;
        if n == 0 || n > self.free {
            return None;
        }
        let len = LOAN as usize;
        let next = self.next as usize;
        let first = find_run(&*self.words, next, len, count)
            .or_else(|| find_run(&*self.words, 0, (next + count - 1).min(len), count))?;
        let mut pos = first;
        let end = first + count;
        while pos < end {
            let w = pos / 64;
            let lo = pos % 64;
            let hi = (end - w * 64).min(64);
            self.words[w] |= bit_mask(lo, hi);
            pos = w * 64 + hi;
        }
        self.free -= n;
        self.next = if end >= len { 0 } else { end as u32 };
        Some(first as u32)
    }

    fn release(&mut self, start: u32, n: u32) {
        let mut pos = start as usize;
        let end = (start.saturating_add(n) as usize).min(LOAN as usize);
        while pos < end {
            let w = pos / 64;
            let lo = pos % 64;
            let hi = (end - w * 64).min(64);
            let mask = bit_mask(lo, hi);
            let prev = self.words[w];
            self.free += (prev & mask).count_ones();
            self.words[w] = prev & !mask;
            pos = w * 64 + hi;
        }
    }
}

#[inline]
fn bit_mask(lo: usize, hi: usize) -> u64 {
    let width = hi - lo;
    if width >= 64 { u64::MAX } else { ((1u64 << width) - 1) << lo }
}

fn find_run(words: &[u64], start: usize, end: usize, n: usize) -> Option<usize> {
    if end.saturating_sub(start) < n {
        return None;
    }
    let mut run = 0usize;
    let mut pos = start;
    while pos < end {
        let w = pos / 64;
        let b = pos % 64;
        let word = words[w];
        if b == 0 && word == u64::MAX {
            run = 0;
            pos += 64;
            continue;
        }
        if b == 0 && word == 0 {
            let avail = (end - pos).min(64);
            if run + avail >= n {
                return Some(pos - run);
            }
            run += avail;
            pos += avail;
            continue;
        }
        let limit = (end - w * 64).min(64);
        let mut rem = limit - b;
        let mut bits = word >> b;
        while rem > 0 {
            if bits & 1 != 0 {
                let taken = (bits.trailing_ones() as usize).min(rem);
                run = 0;
                pos += taken;
                rem -= taken;
                bits = if taken >= 64 { 0 } else { bits >> taken };
            } else {
                let free = (bits.trailing_zeros() as usize).min(rem);
                if run + free >= n {
                    return Some(pos - run);
                }
                run += free;
                pos += free;
                rem -= free;
                bits = if free >= 64 { 0 } else { bits >> free };
            }
        }
    }
    None
}

struct Loan {
    base: u32,
    pool: Mutex<LoanSlots>,
}

pub(super) struct Lent {
    from: u32,
    loans: [OnceLock<Loan>; LOANS],
    asking: Mutex<()>,
    spent: AtomicBool,
}

impl Lent {
    pub(super) fn new(capacity: u32) -> Option<Self> {
        Self::from_text(&std::env::var("LARP_DESC_LEND").unwrap_or_default(), capacity)
    }

    fn from_text(text: &str, capacity: u32) -> Option<Self> {
        let from = match text.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "false" | "no" => return None,
            "always" => capacity,
            _ => capacity / 8,
        };
        Some(Self {
            from,
            loans: [const { OnceLock::new() }; LOANS],
            asking: Mutex::new(()),
            spent: AtomicBool::new(false),
        })
    }

    #[inline]
    pub(super) fn low(&self, free: u32) -> bool {
        free <= self.from
    }

    fn made(&self) -> impl Iterator<Item = &Loan> {
        self.loans.iter().map_while(OnceLock::get)
    }

    pub(super) fn slots(&self) -> (u32, u32) {
        self.made().fold((0, 0), |(all, free), loan| {
            let f = loan.pool.lock().unwrap_or_else(|e| e.into_inner()).free;
            (all + LOAN, free + f)
        })
    }

    fn find(&self, n: u32) -> Option<u32> {
        self.made().find_map(|loan| {
            let mut pool = loan.pool.lock().unwrap_or_else(|e| e.into_inner());
            (pool.free >= n).then(|| pool.alloc(n)).flatten().map(|off| loan.base + off)
        })
    }

    pub(super) fn take(&self, n: u32, lend: impl FnOnce() -> Option<u32>) -> Option<u32> {
        if let Some(at) = self.find(n) {
            return Some(at);
        }
        if self.spent.load(Relaxed) {
            return None;
        }
        let _asking = self.asking.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = self.find(n) {
            return Some(at);
        }
        let next = self.loans.iter().find(|loan| loan.get().is_none());
        let Some((next, base)) = next.and_then(|next| Some((next, lend()?))) else {
            self.spent.store(true, Relaxed);
            return None;
        };
        let _ = next.set(Loan { base, pool: Mutex::new(LoanSlots::new()) });
        self.find(n)
    }

    pub(super) fn give(&self, first: u32, n: u32) {
        if let Some(loan) = self.made().find(|loan| (loan.base..loan.base + LOAN).contains(&first)) {
            loan.pool.lock().unwrap_or_else(|e| e.into_inner()).release(first - loan.base, n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;

    const OWN: u32 = 130_816;

    struct Region(Cell<u32>);

    impl Region {
        fn lend(&self) -> Option<u32> {
            self.0.set(self.0.get().checked_sub(LOAN)?);
            Some(OWN + self.0.get())
        }
    }

    fn play(draws: u32, lent: Option<(&Lent, &Region)>, waits: bool) -> (u32, u32) {
        struct OwnPool {
            free: u32,
            next: usize,
            words: Vec<u64>,
        }
        impl OwnPool {
            fn new(len: u32) -> Self {
                let mut words = vec![0u64; (len as usize).div_ceil(64)];
                let rem = (len as usize) % 64;
                if rem != 0 {
                    *words.last_mut().unwrap() |= !0u64 << rem;
                }
                words[0] |= 1;
                Self { free: len - 1, next: 1, words }
            }
            fn alloc(&mut self, n: u32) -> Option<u32> {
                if n == 0 || n > self.free {
                    return None;
                }
                let len = OWN as usize;
                let c = n as usize;
                let first = find_run(&self.words, self.next, len, c)
                    .or_else(|| find_run(&self.words, 0, (self.next + c - 1).min(len), c))?;
                let mut pos = first;
                let end = first + c;
                while pos < end {
                    let w = pos / 64;
                    let lo = pos % 64;
                    let hi = (end - w * 64).min(64);
                    self.words[w] |= bit_mask(lo, hi);
                    pos = w * 64 + hi;
                }
                self.free -= n;
                self.next = if end >= len { 0 } else { end };
                Some(first as u32)
            }
            fn release(&mut self, first: u32, n: u32) {
                let mut pos = first as usize;
                let end = (first + n) as usize;
                while pos < end {
                    let w = pos / 64;
                    let lo = pos % 64;
                    let hi = (end - w * 64).min(64);
                    let mask = bit_mask(lo, hi);
                    let prev = self.words[w];
                    self.free += (prev & mask).count_ones();
                    self.words[w] = prev & !mask;
                    pos = w * 64 + hi;
                }
            }
        }
        let own = Mutex::new(OwnPool::new(OWN));
        let give = |held: Vec<(u32, u32)>| {
            for (at, n) in held {
                match lent {
                    Some((lent, _)) if at >= OWN => lent.give(at, n),
                    _ => own.lock().unwrap().release(at, n),
                }
            }
        };
        let take = |n: u32| {
            if n < 16 {
                return own.lock().unwrap().alloc(n);
            }
            let low = lent.is_some_and(|(lent, _)| lent.low(own.lock().unwrap().free));
            bundle(low, || own.lock().unwrap().alloc(n), || lent.and_then(|(lent, region)| lent.take(n, || region.lend())))
        };
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut rand = |m: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % u64::from(m)) as u32
        };
        let most = (draws / 40) as usize;
        let mut flying: VecDeque<Vec<(u32, u32)>> = VecDeque::new();
        let (mut dropped, mut waited) = (0, 0);
        for _ in 0..4 * draws / 100 {
            if flying.len() >= most {
                give(flying.pop_front().unwrap());
            }
            let mut held = Vec::new();
            for _ in 0..100 {
                let wants = [u32::from(rand(100) < 85), if rand(12) == 0 { 42 + rand(7) } else { 0 }];
                for n in wants.into_iter().filter(|&n| n != 0) {
                    let mut at = take(n);
                    while at.is_none() && waits {
                        let Some(oldest) = flying.pop_front() else { break };
                        give(oldest);
                        waited += 1;
                        at = take(n);
                    }
                    match at {
                        Some(at) => held.push((at, n)),
                        None => {
                            dropped += 1;
                            break;
                        }
                    }
                }
            }
            flying.push_back(held);
        }
        flying.into_iter().for_each(give);
        assert_eq!(own.lock().unwrap().free, OWN - 1);
        (dropped, waited)
    }

    #[test]
    fn a_club_of_14000_draws_a_frame_drops_none() {
        assert!(play(14_000, None, false).0 > 100);
        let (lent, region) = (Lent::from_text("", OWN).unwrap(), Region(Cell::new(1 << 18)));
        assert_eq!(play(14_000, Some((&lent, &region)), false), (0, 0));
        let (slots, free) = lent.slots();
        assert!(slots != 0 && slots == free, "{slots} {free}");
    }

    #[test]
    fn frames_of_28000_draws_wait_for_the_card_and_drop_none() {
        let (lent, region) = (Lent::from_text("", OWN).unwrap(), Region(Cell::new(1 << 18)));
        let (dropped, waited) = play(28_000, Some((&lent, &region)), true);
        assert_eq!((dropped, lent.slots().0), (0, LOAN * LOANS as u32));
        let (none, more) = play(28_000, None, true);
        assert!(none == 0 && more > waited, "{none} {more} {waited}");
    }

    #[test]
    fn a_common_scene_borrows_nothing_and_never_waits() {
        let (lent, region) = (Lent::from_text("", OWN).unwrap(), Region(Cell::new(1 << 18)));
        assert_eq!(play(8_000, Some((&lent, &region)), true), (0, 0));
        assert_eq!((lent.slots(), region.0.get()), ((0, 0), 1 << 18));
    }

    #[test]
    fn the_switch_says_when_slots_are_lent() {
        for (text, from) in [("", Some(100)), ("1", Some(100)), (" Always ", Some(800)), ("0", None), ("OFF", None)] {
            assert_eq!(Lent::from_text(text, 800).map(|lent| lent.from), from, "{text}");
        }
    }

    #[test]
    fn a_loan_is_made_when_the_last_has_no_room_and_slots_go_back_to_theirs() {
        let (lent, region) = (Lent::from_text("", OWN).unwrap(), Region(Cell::new(2 * LOAN)));
        let take = |n| lent.take(n, || region.lend());
        assert_eq!(take(64), Some(OWN + LOAN));
        for _ in 1..LOAN / 64 {
            assert!(take(64).is_some());
        }
        assert_eq!((lent.slots(), take(48)), ((LOAN, 0), Some(OWN)));
        while take(64).is_some() {}
        assert_eq!((lent.slots().0, lent.take(64, || panic!("asked again"))), (2 * LOAN, None));
        let free = lent.slots().1;
        lent.give(OWN - 64, 64);
        assert_eq!(lent.slots().1, free);
        lent.give(OWN + LOAN, 64);
        assert_eq!((lent.slots().1, take(64)), (free + 64, Some(OWN + LOAN)));
    }
}
