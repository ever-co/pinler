// SPDX-License-Identifier: Apache-2.0
//! The days a question is about.

use ever_pinler_core::contract::{Answer, CallError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// How many days one question covers at most: a year, with some room for the days a week needs to be whole.
pub const LONGEST_DAYS: i64 = 400;

/// Whole days of a project, both ends included, in the time zone the project goes by.
///
/// A part that keeps the moment of each thing takes [`begins`](Self::begins) and [`ends`](Self::ends). One that only knows
/// days, because another service counted them, takes the days as they are and names that service as the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Days {
    /// The first day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub first: Date,
    /// The last day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub last: Date,
    /// The moment the first day begins.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub begins: OffsetDateTime,
    /// The moment the day after the last one begins. It is not one of the days any more.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub ends: OffsetDateTime,
}

impl Days {
    /// How many they are.
    #[must_use]
    pub fn count(&self) -> i64 {
        (self.last - self.first).whole_days() + 1
    }

    /// Whether something at this moment belongs to them.
    #[must_use]
    pub fn hold(&self, at: OffsetDateTime) -> bool {
        self.begins <= at && at < self.ends
    }

    /// Refuses days that end before they begin, more than [`LONGEST_DAYS`], and moments that do not fit them. It is a
    /// mistake of the caller, because a person chooses days on a page that knows the limits.
    pub fn check(&self) -> Answer<()> {
        let count = self.count();
        if !(1..=LONGEST_DAYS).contains(&count) {
            let log = format!("{count} days, and 1 to {LONGEST_DAYS} are read at once");
            return Err(CallError::permanent("wrong_days", log));
        }
        // No zone is more than 14 hours from UTC, and a day can have an hour more or less.
        let hours = (self.ends - self.begins).whole_hours();
        let is_as_long = (hours - count * 24).abs() <= 2;
        let begins = (self.begins - self.first.midnight().assume_utc()).whole_hours();
        if is_as_long && begins.abs() <= 14 {
            return Ok(());
        }
        let log = "the moments do not fit the days".to_owned();
        Err(CallError::permanent("wrong_days", log))
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    /// The days of March in Berlin, where the clock goes on an hour in the night to the 29th.
    fn march() -> Days {
        Days {
            first: date!(2026 - 03 - 01),
            last: date!(2026 - 03 - 31),
            begins: datetime!(2026-02-28 23:00 UTC),
            ends: datetime!(2026-03-31 22:00 UTC),
        }
    }

    #[test]
    fn days_begin_and_end_where_the_project_is() {
        let march = march();
        assert_eq!(march.count(), 31);
        assert_eq!(march.check(), Ok(()));
        assert!(march.hold(datetime!(2026-02-28 23:00 UTC)));
        assert!(!march.hold(datetime!(2026-02-28 22:59 UTC)));
        assert!(!march.hold(datetime!(2026-03-31 22:00 UTC)));
    }

    #[test]
    fn days_that_do_not_fit_are_refused() {
        let march = march();
        let wrong = [
            Days {
                last: date!(2026 - 02 - 28),
                ..march
            },
            Days {
                last: date!(2027 - 04 - 05),
                ..march
            },
            Days {
                ends: datetime!(2026-03-30 22:00 UTC),
                ..march
            },
            Days {
                begins: datetime!(2026-03-01 23:00 UTC),
                ends: datetime!(2026-04-01 22:00 UTC),
                ..march
            },
        ];
        for days in wrong {
            let refused = days.check().expect_err("refused");
            assert_eq!(refused.code, "wrong_days", "{}", refused.log);
        }
    }
}
