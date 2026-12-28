// SPDX-License-Identifier: Apache-2.0
//! The ceilings that stop a sample before its call: the money of a month and the attempts of a day of a workspace, and
//! the rest of a route that failed again and again.
//!
//! A workspace that set no monthly ceiling has 125 percent of what its engines are projected to cost a month, from the
//! price of a sample each engine had when it was saved. Without a set ceiling and without a priced engine there is no
//! money ceiling, and the attempts still hold. A day allows one and a half times the samples its plan holds, rounded up.
//! A route whose last five attempts in a workspace all failed rests for an hour.

use time::Duration;

use crate::domain::cost::DAYS_A_MONTH;

/// How many failures in a row put a route to rest.
pub(crate) const FAILURES_IN_A_ROW: u64 = 5;
/// How long a route rests.
pub(crate) const REST: Duration = Duration::HOUR;

/// An engine that is on, as its plan reads: samples a day and the price of a sample, with the judge's reading, when its
/// engines were saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlannedEngine {
    pub(crate) samples_per_day: u64,
    pub(crate) sample_micros: Option<u64>,
}

/// The plan of one project: the prompts it asks and its engines that are on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectPlan {
    pub(crate) prompts: u64,
    pub(crate) engines: Vec<PlannedEngine>,
}

/// The samples a day the plans hold.
pub(crate) fn planned_a_day(plans: &[ProjectPlan]) -> u64 {
    plans
        .iter()
        .map(|plan| {
            let samples: u64 = plan.engines.iter().map(|one| one.samples_per_day).sum();
            plan.prompts.saturating_mul(samples)
        })
        .fold(0, u64::saturating_add)
}

/// What the plans cost a month, from the prices of their engines; an engine without a price adds nothing.
pub(crate) fn projected_a_month(plans: &[ProjectPlan]) -> u64 {
    plans
        .iter()
        .flat_map(|plan| plan.engines.iter().map(move |one| (plan.prompts, one)))
        .map(|(prompts, one)| {
            let samples = prompts
                .saturating_mul(one.samples_per_day)
                .saturating_mul(DAYS_A_MONTH);
            samples.saturating_mul(one.sample_micros.unwrap_or(0))
        })
        .fold(0, u64::saturating_add)
}

/// The ceiling of a month: the one the workspace set, or 125 percent of the projection; none without either.
pub(crate) fn monthly_ceiling(set_micros: Option<u64>, projection_micros: u64) -> Option<u64> {
    let default = (projection_micros > 0).then(|| projection_micros.saturating_mul(5) / 4);
    set_micros.or(default)
}

/// The attempts a day allows: one and a half times its planned samples, rounded up.
pub(crate) const fn daily_attempts(planned: u64) -> u64 {
    planned.saturating_mul(3).div_ceil(2)
}

/// What a workspace spent and may spend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Budget {
    /// The ceiling of the month, in millionths of a US dollar.
    pub(crate) ceiling_micros: Option<u64>,
    /// What the asked samples and the judge's readings of the month cost so far.
    pub(crate) spent_micros: u64,
    /// The samples the plans hold a day, and the samples asked today.
    pub(crate) planned_a_day: u64,
    pub(crate) asked_today: u64,
}

impl Budget {
    /// Whether one more sample at this price stays under both ceilings.
    pub(crate) fn allows(&self, price_micros: u64) -> bool {
        self.money_allows(price_micros) && self.asked_today < daily_attempts(self.planned_a_day)
    }

    /// Whether this much more stays under the ceiling of the month.
    pub(crate) fn money_allows(&self, price_micros: u64) -> bool {
        let after = self.spent_micros.saturating_add(price_micros);
        self.ceiling_micros.is_none_or(|ceiling| after <= ceiling)
    }

    /// What is left of the month, when there is a ceiling.
    pub(crate) fn left_micros(&self) -> Option<u64> {
        let ceiling = self.ceiling_micros?;
        Some(ceiling.saturating_sub(self.spent_micros))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn engine(samples_per_day: u64, sample_micros: Option<u64>) -> PlannedEngine {
        PlannedEngine {
            samples_per_day,
            sample_micros,
        }
    }

    #[test]
    fn the_default_ceiling_is_a_quarter_over_the_projection() {
        let plans = [
            ProjectPlan {
                prompts: 50,
                engines: vec![engine(3, Some(11_000)), engine(1, None)],
            },
            ProjectPlan {
                prompts: 2,
                engines: vec![engine(1, Some(1_000))],
            },
        ];
        assert_eq!(planned_a_day(&plans), 202);
        assert_eq!(projected_a_month(&plans), 49_560_000);
        assert_eq!(monthly_ceiling(None, 49_560_000), Some(61_950_000));
        assert_eq!(
            monthly_ceiling(Some(5_000_000), 49_560_000),
            Some(5_000_000),
            "the set one wins"
        );
        assert_eq!(
            monthly_ceiling(None, 0),
            None,
            "nothing priced, no money ceiling"
        );
    }

    #[test]
    fn a_sample_past_either_ceiling_is_not_allowed() {
        let budget = Budget {
            ceiling_micros: Some(100_000),
            spent_micros: 89_000,
            planned_a_day: 4,
            asked_today: 5,
        };
        assert_eq!(daily_attempts(4), 6);
        assert_eq!(daily_attempts(3), 5, "rounded up");
        assert!(budget.allows(11_000), "up to the ceiling itself");
        assert!(!budget.allows(11_001));
        assert_eq!(budget.left_micros(), Some(11_000));
        let tired = Budget {
            asked_today: 6,
            ..budget
        };
        assert!(!tired.allows(0), "the attempts of the day are used");
        assert!(tired.money_allows(0), "money alone still allows it");
        let open = Budget {
            ceiling_micros: None,
            ..budget
        };
        assert!(open.allows(u64::MAX));
        assert_eq!(open.left_micros(), None);
    }
}
