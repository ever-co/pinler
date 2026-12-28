// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `usage`, `usage.month@1`.
//!
//! A workspace may have a limit of metered calls per calendar month in UTC, set by the operator. The module `research`
//! reserves the calls a run plans in the transaction that queues its paid step, so a run over the limit fails before any
//! supplier is called. The module `content` reserves one unit for each attempt of a writing model in the same way, and
//! reads the month to say what is left before a person starts one. With the feature `testing` there is a fake that reads
//! the months from a file and keeps what it was asked.

#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, Nothing};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most units one reservation, and one month, can hold.
pub const LARGEST_UNITS: u64 = 2_147_483_646;

/// What a person reads about a run that would pass the limit of the month. Whoever reserves says the same.
pub const LIMIT_REACHED: &str =
    "The tenant monthly metered-run limit has been reached. No provider call was made.";

/// The month of a workspace as a person sees it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct MonthView {
    /// The month in UTC, such as `2026-12`.
    pub month: String,
    /// How many metered runs were reserved this month.
    pub metered_runs: u64,
    /// How many units were reserved: one per metered run, and the further calls of runs counted per call.
    pub reserved_units: u64,
    /// The limit of the operator, or nothing without one.
    pub limit: Option<u64>,
    /// What is left of the limit, never below 0, or nothing without a limit.
    pub remaining: Option<u64>,
}

impl MonthView {
    /// The view of a month with these counts under this limit.
    #[must_use]
    pub fn of(month: &str, metered_runs: u64, additional_units: u64, limit: Option<u64>) -> Self {
        let reserved_units = metered_runs.saturating_add(additional_units);
        let remaining = limit.map(|limit| limit.saturating_sub(reserved_units));
        Self {
            month: month.to_owned(),
            metered_runs,
            reserved_units,
            limit,
            remaining,
        }
    }
}

/// The calls one run plans: the units of its plan, one for a run counted once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Reserve {
    /// How many, 1 to [`LARGEST_UNITS`].
    pub units: u64,
}

impl Reserve {
    /// Refuses a reservation of no unit or of more than [`LARGEST_UNITS`]. Whoever implements [`Usage`] asks this first.
    pub fn check(self) -> Answer<()> {
        if (1..=LARGEST_UNITS).contains(&self.units) {
            return Ok(());
        }
        let log = format!(
            "a reservation of {} units, and 1 to {LARGEST_UNITS} are taken",
            self.units
        );
        Err(CallError::permanent("out_of_range", log))
    }
}

contract! {
    /// The month of the workspace a call is for.
    pub trait Usage = "usage.month" @ 1, Service {
        /// The month as it stands now.
        fn month(Nothing) -> MonthView as "month", resend Safe;
        /// Counts one metered run with these units, in the transaction of the caller, when they fit under the limit.
        /// `false` when they do not fit, and then nothing is counted. A repeat would count twice.
        fn reserve(in transaction, Reserve) -> bool as "reserve", resend Never;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn a_reservation_is_never_sent_twice() {
        let operations = <dyn Usage as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("month", Resend::Safe, false),
            ("reserve", Resend::Never, true),
        ];
        assert_eq!(marks, expected);
        let name = <dyn Usage as Contract>::CONTRACT.to_string();
        assert_eq!(name, "usage.month@1");
    }

    #[test]
    fn what_is_left_never_goes_below_nothing() {
        let view = MonthView::of("2026-12", 3, 4, Some(5));
        assert_eq!((view.reserved_units, view.remaining), (7, Some(0)));
        let open = MonthView::of("2026-12", 3, 0, None);
        assert_eq!((open.reserved_units, open.remaining), (3, None));
        let written = serde_json::to_value(&view).expect("JSON");
        let expected = serde_json::json!({
            "month": "2026-12", "metered_runs": 3, "reserved_units": 7, "limit": 5, "remaining": 0,
        });
        assert_eq!(written, expected);
    }

    #[test]
    fn a_reservation_holds_one_unit_or_more() {
        assert_eq!(Reserve { units: 1 }.check(), Ok(()));
        assert_eq!(
            Reserve {
                units: LARGEST_UNITS
            }
            .check(),
            Ok(())
        );
        for wrong in [0, LARGEST_UNITS + 1] {
            let refused = Reserve { units: wrong }.check().expect_err("refused");
            assert_eq!(refused.code, "out_of_range");
        }
    }
}
