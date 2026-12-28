// SPDX-License-Identifier: Apache-2.0
//! The four search measures, the period a range is compared with, and the points of a chart.
//!
//! Clicks and impressions add up. The click rate is clicks over impressions; the average position is weighted by
//! impressions, so it is the sum of the positions times their impressions over the impressions. Both are worked out
//! from the sums, never averaged from averages.

use ever_pinler_site_source_api::Day;
use time::Duration;

use crate::domain::days::Days;

/// The sums a row or a total holds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Sums {
    pub(crate) clicks: i64,
    pub(crate) impressions: i64,
    /// The position times the impressions, added up.
    pub(crate) position_sum: f64,
}

impl Sums {
    /// Both together.
    #[must_use]
    pub(crate) fn plus(self, other: Self) -> Self {
        Self {
            clicks: self.clicks + other.clicks,
            impressions: self.impressions + other.impressions,
            position_sum: self.position_sum + other.position_sum,
        }
    }

    /// What is in `self` and not in `other`, never below zero: the hidden queries of a total and its rows.
    #[must_use]
    pub(crate) fn beyond(self, other: Self) -> Self {
        Self {
            clicks: (self.clicks - other.clicks).max(0),
            impressions: (self.impressions - other.impressions).max(0),
            position_sum: (self.position_sum - other.position_sum).max(0.0),
        }
    }

    /// Clicks over impressions; nothing without impressions.
    #[must_use]
    pub(crate) fn click_rate(self) -> Option<f64> {
        (self.impressions > 0).then(|| ratio(self.clicks, self.impressions))
    }

    /// The average position weighted by impressions, to one decimal; nothing without impressions.
    #[must_use]
    pub(crate) fn position(self) -> Option<f64> {
        (self.impressions > 0).then(|| {
            let average = self.position_sum / whole(self.impressions);
            (average * 10.0).round() / 10.0
        })
    }
}

/// A count as a float.
#[expect(
    clippy::cast_precision_loss,
    reason = "clicks and impressions of a site stay far below the 52 bits a float holds exactly"
)]
pub(crate) fn whole(value: i64) -> f64 {
    value as f64
}

fn ratio(part: i64, whole_number: i64) -> f64 {
    whole(part) / whole(whole_number)
}

/// How a measure changed from before to after: the difference, and the share where there was something before.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Change {
    pub(crate) difference: f64,
    /// `after / before - 1`.
    pub(crate) share: Option<f64>,
}

/// The change of a measure.
#[must_use]
pub(crate) fn change(before: f64, after: f64) -> Change {
    let share = (before > 0.0).then(|| after / before - 1.0);
    Change {
        difference: after - before,
        share,
    }
}

/// What a range is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compare {
    /// The same number of days just before.
    Previous,
    /// The same days 52 weeks earlier, so weekdays meet.
    Year,
}

/// The days a range is compared with.
#[must_use]
pub(crate) fn compared(range: Days, compare: Compare) -> Days {
    match compare {
        Compare::Previous => {
            let last = range.first.previous();
            Days {
                first: last.minus(range.count() - 1),
                last,
            }
        }
        Compare::Year => Days {
            first: range.first.minus(52 * 7),
            last: range.last.minus(52 * 7),
        },
    }
}

/// How the points of a chart are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Points {
    Day,
    /// A week starts on Monday.
    Week,
    /// A calendar month.
    Month,
}

/// The first day of the point a day belongs to.
#[must_use]
pub(crate) fn point_of(day: Day, points: Points) -> Day {
    match points {
        Points::Day => day,
        Points::Week => {
            let back = day.0.weekday().number_days_from_monday();
            Day(day.0 - Duration::days(i64::from(back)))
        }
        Points::Month => Day(day.0.replace_day(1).unwrap_or(day.0)),
    }
}

/// The default range: the last 28 days up to the newest settled day.
#[must_use]
pub(crate) fn last_settled_weeks(newest_settled: Day) -> Days {
    Days {
        first: newest_settled.minus(27),
        last: newest_settled,
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn rates_and_positions_come_from_the_sums() {
        let one = Sums {
            clicks: 40,
            impressions: 400,
            position_sum: 2.1 * 400.0,
        };
        let two = Sums {
            clicks: 30,
            impressions: 500,
            position_sum: 2.6 * 500.0,
        };
        let both = one.plus(two);
        assert_eq!(both.click_rate(), Some(70.0 / 900.0));
        assert_eq!(both.position(), Some(2.4), "(840 + 1300) / 900 = 2.38");
        assert_eq!(Sums::default().position(), None);
        let rows = Sums {
            clicks: 50,
            impressions: 1_000,
            position_sum: 0.0,
        };
        assert_eq!(rows.beyond(both).clicks, 0, "never below zero");
        assert_eq!(both.beyond(one).impressions, 500);
    }

    #[test]
    fn a_change_has_a_share_only_where_there_was_something_before() {
        assert_eq!(
            change(100.0, 150.0),
            Change {
                difference: 50.0,
                share: Some(0.5)
            }
        );
        assert_eq!(change(0.0, 10.0).share, None);
    }

    #[test]
    fn a_range_is_compared_with_the_days_before_or_52_weeks_earlier() {
        let range = Days {
            first: Day(date!(2026 - 02 - 02)),
            last: Day(date!(2026 - 03 - 01)),
        };
        let previous = compared(range, Compare::Previous);
        assert_eq!(
            (previous.first, previous.last),
            (Day(date!(2026 - 01 - 05)), Day(date!(2026 - 02 - 01)))
        );
        let year = compared(range, Compare::Year);
        assert_eq!(year.first, Day(date!(2025 - 02 - 03)));
        assert_eq!(year.first.0.weekday(), range.first.0.weekday());
        assert_eq!(year.count(), 28);
    }

    #[test]
    fn points_start_on_a_monday_or_the_first_of_a_month() {
        let sunday = Day(date!(2026 - 03 - 01));
        assert_eq!(point_of(sunday, Points::Week), Day(date!(2026 - 02 - 23)));
        let monday = point_of(sunday, Points::Week).0.weekday();
        assert_eq!(monday, time::Weekday::Monday);
        let late = Day(date!(2026 - 02 - 27));
        assert_eq!(point_of(late, Points::Month), Day(date!(2026 - 02 - 01)));
        assert_eq!(point_of(late, Points::Day), late);
        let range = last_settled_weeks(sunday);
        assert_eq!(
            (range.first, range.count()),
            (Day(date!(2026 - 02 - 02)), 28)
        );
    }
}
