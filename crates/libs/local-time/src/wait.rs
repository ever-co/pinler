// SPDX-License-Identifier: Apache-2.0
//! When a wait ends.

use std::iter::successors;
use std::num::NonZeroU16;

use time::{Date, Duration, OffsetDateTime, Time, Weekday};

use crate::Zone;

/// Today, when its time is still to come, or one of the 31 days after it.
const DAYS_AHEAD: usize = 32;

/// How long to wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// Real hours, whatever the clock does.
    Hours(u16),
    /// Days later, at this time of day or, without one, at the same time of day.
    Days(NonZeroU16, Option<Time>),
    /// The next such day of the week at this time. It can be today.
    Weekday(Weekday, Time),
    /// The next such day of a month at this time. It can be today. A month that is too short ends the
    /// wait on its last day, so 31 is the end of every month.
    DayOfMonth(u8, Time),
}

impl Wait {
    /// When a wait ends that begins at `from`, by the clock there. It is never before `from`. None: no month has such a
    /// day, or the end is after the year 9999.
    pub fn end(self, zone: &Zone, from: OffsetDateTime) -> Option<OffsetDateTime> {
        let local = zone.local(from);
        match self {
            Self::Hours(hours) => from.checked_add(Duration::hours(hours.into())),
            Self::Days(days, time) => {
                let day = local
                    .date()
                    .checked_add(Duration::days(days.get().into()))?;
                zone.at(day, time.unwrap_or(local.time()))
            }
            Self::Weekday(weekday, time) => next(zone, from, time, |day| day.weekday() == weekday),
            Self::DayOfMonth(number @ 1..=31, time) => next(zone, from, time, |day| {
                let last = day.month().length(day.year());
                day.day() == number.min(last)
            }),
            Self::DayOfMonth(..) => None,
        }
    }
}

/// The first of these days, from today on, whose time is still to come.
fn next(
    zone: &Zone,
    from: OffsetDateTime,
    time: Time,
    is_wanted: impl Fn(&Date) -> bool,
) -> Option<OffsetDateTime> {
    let days = successors(Some(zone.local(from).date()), |day| day.next_day());
    let days = days.take(DAYS_AHEAD).filter(is_wanted);
    let mut ends = days.filter_map(|day| zone.at(day, time));
    ends.find(|end| *end > from)
}
