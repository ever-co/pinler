// SPDX-License-Identifier: Apache-2.0
//! Which days an import reads.
//!
//! A source gives every day up to yesterday. The first import reads back as far as the module asks and the source keeps,
//! the newest day first, so the screens fill from today backwards. The daily import reads again the days the source may
//! still correct, and every day younger than ten days that is not settled yet. A person may ask for days to be read
//! again.

use ever_pinler_site_source_api::Day;
use time::{Date, Month};

/// A day that is not settled after this many days is taken as it is.
pub(crate) const FRESH_DAYS: u32 = 10;

/// A range of days, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Days {
    /// The oldest day.
    pub(crate) first: Day,
    /// The newest day.
    pub(crate) last: Day,
}

impl Days {
    /// How many days it holds.
    #[must_use]
    pub(crate) fn count(self) -> u32 {
        let span = self.first.days_to(self.last) + 1;
        u32::try_from(span).unwrap_or_default()
    }

    /// The day before `day` in this range, reading from the newest day back; nothing after the oldest.
    #[must_use]
    pub(crate) fn after(self, day: Day) -> Option<Day> {
        let earlier = day.previous();
        (earlier >= self.first).then_some(earlier)
    }
}

/// The same day of the month `months` earlier, or the last day of that month when it is shorter.
#[must_use]
pub(crate) fn months_before(day: Day, months: u32) -> Day {
    let date = day.0;
    let total = date.year() * 12 + i32::from(u8::from(date.month())) - 1;
    let wanted = total - i32::try_from(months).unwrap_or(i32::MAX / 2);
    let year = wanted.div_euclid(12);
    let month_number = u8::try_from(wanted.rem_euclid(12) + 1).unwrap_or(1);
    let month = Month::try_from(month_number).unwrap_or(Month::January);
    let last_day = month.length(year);
    let day_of_month = date.day().min(last_day);
    let found = Date::from_calendar_date(year, month, day_of_month).unwrap_or(date);
    Day(found)
}

/// The days of a first import: from `months` back, or as far as the source keeps if that is less, up to yesterday.
#[must_use]
pub(crate) fn first_import(today: Day, keeps_days: u32, months: u32) -> Days {
    let last = today.previous();
    let wanted = months_before(today, months);
    let kept = today.minus(keeps_days);
    let first = wanted.max(kept);
    Days { first, last }
}

/// Why days asked to be read again are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepairRefused {
    /// The first day comes after the last.
    Backwards,
    /// The last day is today or later; a source gives days up to yesterday.
    Future,
    /// The first day is older than the source keeps or the module reads.
    TooOld(Day),
}

/// The days a person asks to be read again, inside what a first import would read today.
pub(crate) fn repair(
    today: Day,
    asked: Days,
    keeps_days: u32,
    months: u32,
) -> Result<Days, RepairRefused> {
    let possible = first_import(today, keeps_days, months);
    if asked.first > asked.last {
        return Err(RepairRefused::Backwards);
    }
    if asked.last > possible.last {
        return Err(RepairRefused::Future);
    }
    if asked.first < possible.first {
        return Err(RepairRefused::TooOld(possible.first));
    }
    Ok(asked)
}

/// The days of a daily import: the days the source may still correct, the oldest day not settled within the last
/// [`FRESH_DAYS`], and yesterday.
#[must_use]
pub(crate) fn daily_import(today: Day, corrects_days: u32, oldest_open: Option<Day>) -> Days {
    let last = today.previous();
    let corrected = today.minus(corrects_days.max(1));
    let fresh_limit = today.minus(FRESH_DAYS);
    let open = oldest_open.filter(|day| *day >= fresh_limit);
    let first = open.map_or(corrected, |open| open.min(corrected));
    Days { first, last }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn months_back_land_on_the_same_day_or_the_end_of_a_shorter_month() {
        let cases = [
            (date!(2026 - 03 - 02), 16, date!(2024 - 11 - 02)),
            (date!(2026 - 03 - 31), 1, date!(2026 - 02 - 28)),
            (date!(2024 - 03 - 31), 1, date!(2024 - 02 - 29)),
            (date!(2026 - 01 - 15), 13, date!(2024 - 12 - 15)),
            (date!(2026 - 01 - 15), 0, date!(2026 - 01 - 15)),
        ];
        for (from, months, expected) in cases {
            let found = months_before(Day(from), months);
            assert_eq!(found, Day(expected), "{from} {months}");
        }
    }

    #[test]
    fn a_first_import_reads_sixteen_months_or_what_the_source_keeps() {
        let today = Day(date!(2026 - 03 - 02));
        let long = first_import(today, 480, 16);
        assert_eq!(
            long.first,
            Day(date!(2024 - 11 - 07)),
            "the source keeps 480 days"
        );
        assert_eq!(long.last, Day(date!(2026 - 03 - 01)));
        assert_eq!(long.count(), 480);
        let short = first_import(today, 1_000, 3);
        assert_eq!(short.first, Day(date!(2025 - 12 - 02)));
    }

    #[test]
    fn days_to_read_again_stay_inside_what_the_source_keeps() {
        let today = Day(date!(2026 - 03 - 02));
        let days = |first, last| Days {
            first: Day(first),
            last: Day(last),
        };
        let fine = days(date!(2026 - 02 - 01), date!(2026 - 03 - 01));
        assert_eq!(repair(today, fine, 480, 16), Ok(fine));
        let backwards = days(date!(2026 - 02 - 10), date!(2026 - 02 - 01));
        assert_eq!(
            repair(today, backwards, 480, 16),
            Err(RepairRefused::Backwards)
        );
        let today_too = days(date!(2026 - 02 - 10), date!(2026 - 03 - 02));
        assert_eq!(
            repair(today, today_too, 480, 16),
            Err(RepairRefused::Future)
        );
        let old = days(date!(2025 - 01 - 01), date!(2025 - 02 - 01));
        assert_eq!(
            repair(today, old, 90, 16),
            Err(RepairRefused::TooOld(Day(date!(2025 - 12 - 02))))
        );
    }

    #[test]
    fn a_daily_import_reads_the_corrected_days_and_the_open_fresh_ones() {
        let today = Day(date!(2026 - 03 - 02));
        let usual = daily_import(today, 4, None);
        assert_eq!(
            (usual.first, usual.last, usual.count()),
            (today.minus(4), today.minus(1), 4)
        );
        let open = daily_import(today, 4, Some(today.minus(8)));
        assert_eq!(open.first, today.minus(8));
        let too_old = daily_import(today, 4, Some(today.minus(11)));
        assert_eq!(
            too_old.first,
            today.minus(4),
            "a day older than ten days is taken as it is"
        );
        let recent = daily_import(today, 4, Some(today.minus(2)));
        assert_eq!(recent.first, today.minus(4));
    }

    #[test]
    fn a_range_is_read_from_its_newest_day_back() {
        let days = Days {
            first: Day(date!(2026 - 02 - 26)),
            last: Day(date!(2026 - 02 - 28)),
        };
        assert_eq!(days.after(days.last), Some(Day(date!(2026 - 02 - 27))));
        assert_eq!(days.after(Day(date!(2026 - 02 - 27))), Some(days.first));
        assert_eq!(days.after(days.first), None);
    }
}
