// SPDX-License-Identifier: Apache-2.0
//! When a fall of clicks is told: the clicks of the newest 7 settled days against the 7 before, from at least 20, by
//! more than the share the workspace set.

use ever_pinler_site_source_api::Day;

use crate::domain::days::Days;

/// The settled days whose clicks are compared with as many days before them.
pub(crate) const FELL_DAYS: u32 = 7;
/// The fewest clicks in the days before for a fall to be told: a handful of clicks moves by chance.
const FELL_FROM: i64 = 20;

/// The newest 7 days up to the newest settled one, and the 7 before them.
#[must_use]
pub(crate) fn weeks(newest_settled: Day) -> (Days, Days) {
    let after = Days {
        first: newest_settled.minus(FELL_DAYS - 1),
        last: newest_settled,
    };
    let before = Days {
        first: newest_settled.minus(2 * FELL_DAYS - 1),
        last: newest_settled.minus(FELL_DAYS),
    };
    (after, before)
}

/// How much clicks fell, in whole percent rounded down, when they fell from at least 20 by more than `threshold`
/// percent.
#[must_use]
pub(crate) fn fell_by(before: i64, after: i64, threshold: u32) -> Option<u32> {
    if before < FELL_FROM || after >= before {
        return None;
    }
    let lost = (before - after) * 100;
    let more = lost > i64::from(threshold) * before;
    more.then(|| u32::try_from(lost / before).unwrap_or(100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fall_is_told_only_past_the_threshold_and_from_20_clicks() {
        assert_eq!(fell_by(100, 70, 30), None, "30 percent is not more than 30");
        assert_eq!(fell_by(100, 69, 30), Some(31));
        assert_eq!(fell_by(100, 0, 30), Some(100));
        assert_eq!(fell_by(20, 13, 30), Some(35), "7 of 20 lost");
        assert_eq!(fell_by(19, 0, 30), None, "too few clicks before");
        assert_eq!(fell_by(100, 100, 5), None);
        assert_eq!(fell_by(100, 140, 5), None, "a rise");
        assert_eq!(fell_by(300, 200, 5), Some(33), "rounded down");
        assert_eq!(
            fell_by(300, 200, 34),
            None,
            "33.3 percent under the setting of 34"
        );
    }

    #[test]
    fn the_two_weeks_end_with_the_newest_settled_day() {
        let day = |text: &str| Day::parse(text).expect("a day");
        let (after, before) = weeks(day("2026-03-01"));
        assert_eq!(
            (after.first, after.last, before.first, before.last),
            (
                day("2026-02-23"),
                day("2026-03-01"),
                day("2026-02-16"),
                day("2026-02-22")
            )
        );
    }
}
