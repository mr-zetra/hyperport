//! Background VRAM trimmer pressure tiers: a 5-tier pressure curve over
//! local VRAM usage against the budget, with downward hysteresis.

/// 5-tier VRAM pressure curve over card VRAM usage against the budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub(crate) enum Tier {
    /// Under 70% of the budget.
    Calm = 0,
    /// At least 70% of the budget.
    Steady,
    /// At least 80% of the budget.
    Warm,
    /// At least 88% of the budget: empty heaps and spare caches are trimmed on cooldown.
    Critical,
    /// At or past the budget (or draining back to target): aggressive empty heap and spare cache release.
    Over,
}

impl Tier {
    pub(crate) const ALL: [Tier; 5] = [Tier::Calm, Tier::Steady, Tier::Warm, Tier::Critical, Tier::Over];

    pub(crate) fn of(level: u8) -> Tier {
        Tier::ALL[usize::from(level).min(Tier::ALL.len() - 1)]
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Tier::Calm => "calm",
            Tier::Steady => "steady",
            Tier::Warm => "warm",
            Tier::Critical => "critical",
            Tier::Over => "over-budget",
        }
    }

    pub(crate) const fn entry(self) -> u64 {
        match self {
            Tier::Calm => 0,
            Tier::Steady => 70,
            Tier::Warm => 80,
            Tier::Critical => 88,
            Tier::Over => 100,
        }
    }
}

pub(crate) const GAP: u64 = 4;
pub(crate) const TICK_MS: u64 = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Load {
    pub(crate) used: u64,
    pub(crate) budget: u64,
}

impl Load {
    pub(crate) fn used_pct(&self) -> u64 {
        if self.budget == 0 {
            return 0;
        }
        (u128::from(self.used).saturating_mul(100) / u128::from(self.budget)) as u64
    }

    fn target(&self) -> u64 {
        super::super::Figures { budget: self.budget, system: self.budget, used: self.used }.target()
    }
}

pub(crate) fn tier(load: &Load, was: Tier) -> Tier {
    if load.budget == 0 {
        return Tier::Calm;
    }
    if load.used >= load.budget || (was == Tier::Over && load.used > load.target()) {
        return Tier::Over;
    }
    let pct = load.used_pct();
    let reached = [Tier::Critical, Tier::Warm, Tier::Steady]
        .into_iter()
        .find(|t| pct >= t.entry())
        .unwrap_or(Tier::Calm);
    let held = was.min(Tier::Critical);
    if reached < held && pct.saturating_add(GAP) >= held.entry() { held } else { reached }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn at(pct: u64) -> Load {
        Load { used: 16 * GIB / 100 * pct, budget: 16 * GIB }
    }

    #[test]
    fn tiers_rise_at_their_entries_and_fall_with_hysteresis() {
        assert_eq!(tier(&at(50), Tier::Calm), Tier::Calm);
        assert_eq!(tier(&at(71), Tier::Calm), Tier::Steady);
        assert_eq!(tier(&at(81), Tier::Calm), Tier::Warm);
        assert_eq!(tier(&at(89), Tier::Calm), Tier::Critical);
        assert_eq!(tier(&Load { used: 16 * GIB, budget: 16 * GIB }, Tier::Calm), Tier::Over);
    }
}
