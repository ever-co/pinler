// SPDX-License-Identifier: Apache-2.0
//! Four time zones in the spring of 2026, which is when the tests happen.

use time::macros::datetime;
use time::{Date, Duration, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

/// A time zone the fake knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Zone {
    Utc,
    Berlin,
    NewYork,
    Sydney,
}

fn hours(hours: i8) -> UtcOffset {
    UtcOffset::from_hms(hours, 0, 0).expect("an offset")
}

impl Zone {
    pub(super) fn read(name: &str) -> Option<Self> {
        match name {
            "UTC" => Some(Self::Utc),
            "Europe/Berlin" => Some(Self::Berlin),
            "America/New_York" => Some(Self::NewYork),
            "Australia/Sydney" => Some(Self::Sydney),
            _ => None,
        }
    }

    /// The hours before and after the clock changes, and when it does.
    const fn change(self) -> Option<(i8, i8, OffsetDateTime)> {
        match self {
            Self::Utc => None,
            Self::Berlin => Some((1, 2, datetime!(2026-03-29 01:00 UTC))),
            Self::NewYork => Some((-5, -4, datetime!(2026-03-08 07:00 UTC))),
            Self::Sydney => Some((11, 10, datetime!(2026-04-04 16:00 UTC))),
        }
    }

    fn offset(self, at: OffsetDateTime) -> UtcOffset {
        let Some((before, after, changes)) = self.change() else {
            return UtcOffset::UTC;
        };
        hours(if at < changes { before } else { after })
    }

    /// The moment of this day and this time there. A time that the clock leaves out is the one an hour later, and of one that
    /// comes twice it is the first.
    fn moment(self, date: Date, time: Time) -> OffsetDateTime {
        let there = PrimitiveDateTime::new(date, time);
        let Some((before, after, changes)) = self.change() else {
            return there.assume_utc();
        };
        let by_the_old_clock = there.assume_offset(hours(before));
        let by_the_new_clock = there.assume_offset(hours(after));
        if by_the_old_clock < changes || by_the_new_clock < changes {
            by_the_old_clock
        } else {
            by_the_new_clock
        }
    }

    /// So many days later there, at this time of the day or at the same one.
    pub(super) fn days_later(
        self,
        now: OffsetDateTime,
        days: u16,
        at: Option<Time>,
    ) -> OffsetDateTime {
        let there = now.to_offset(self.offset(now));
        let date = there.date() + Duration::days(days.into());
        self.moment(date, at.unwrap_or_else(|| there.time()))
    }
}
