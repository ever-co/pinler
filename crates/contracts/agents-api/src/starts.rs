// SPDX-License-Identifier: Apache-2.0
//! On which days an assistant starts by itself.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, Time, Weekday};

/// When an assistant starts by itself, in the time zone of its project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Starts {
    /// On which days.
    pub days: StartDays,
    /// At what time.
    pub at: StartTime,
}

/// The days of a rhythm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StartDays {
    /// Every day.
    EveryDay,
    /// Monday to Friday.
    Weekdays,
    /// Mondays.
    Mondays,
    /// Tuesdays.
    Tuesdays,
    /// Wednesdays.
    Wednesdays,
    /// Thursdays.
    Thursdays,
    /// Fridays.
    Fridays,
    /// Saturdays.
    Saturdays,
    /// Sundays.
    Sundays,
    /// The first of each month.
    FirstOfMonth,
    /// The first Monday of each month.
    FirstMonday,
}

impl StartDays {
    /// Whether this day is one of them.
    #[must_use]
    pub fn hold(self, day: Date) -> bool {
        let weekday = day.weekday();
        match self {
            Self::EveryDay => true,
            Self::Weekdays => !matches!(weekday, Weekday::Saturday | Weekday::Sunday),
            Self::Mondays => weekday == Weekday::Monday,
            Self::Tuesdays => weekday == Weekday::Tuesday,
            Self::Wednesdays => weekday == Weekday::Wednesday,
            Self::Thursdays => weekday == Weekday::Thursday,
            Self::Fridays => weekday == Weekday::Friday,
            Self::Saturdays => weekday == Weekday::Saturday,
            Self::Sundays => weekday == Weekday::Sunday,
            Self::FirstOfMonth => day.day() == 1,
            Self::FirstMonday => weekday == Weekday::Monday && day.day() <= 7,
        }
    }

    /// How a person reads it, such as "Mondays".
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::EveryDay => "Every day",
            Self::Weekdays => "Weekdays",
            Self::Mondays => "Mondays",
            Self::Tuesdays => "Tuesdays",
            Self::Wednesdays => "Wednesdays",
            Self::Thursdays => "Thursdays",
            Self::Fridays => "Fridays",
            Self::Saturdays => "Saturdays",
            Self::Sundays => "Sundays",
            Self::FirstOfMonth => "The first of the month",
            Self::FirstMonday => "The first Monday of the month",
        }
    }
}

/// A time of a day, written `08:00`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = "^([01][0-9]|2[0-3]):[0-5][0-9]$"))]
pub struct StartTime(Time);

/// A text that is no time of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoStartTime;

impl std::fmt::Display for NoStartTime {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be a time of the day from 00:00 to 23:59, such as 08:00")
    }
}

impl std::error::Error for NoStartTime {}

impl StartTime {
    /// Reads one.
    pub fn parse(text: &str) -> Result<Self, NoStartTime> {
        let (hour, minute) = text.split_once(':').ok_or(NoStartTime)?;
        let digits = |part: &str| {
            let is_number = part.len() == 2 && part.chars().all(|one| one.is_ascii_digit());
            is_number.then(|| part.parse().ok()).flatten()
        };
        let (hour, minute) = digits(hour).zip(digits(minute)).ok_or(NoStartTime)?;
        let time = Time::from_hms(hour, minute, 0);
        time.map(Self).map_err(|_| NoStartTime)
    }

    /// The time.
    #[must_use]
    pub const fn time(self) -> Time {
        self.0
    }
}

impl std::fmt::Display for StartTime {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:02}:{:02}", self.0.hour(), self.0.minute())
    }
}

impl TryFrom<String> for StartTime {
    type Error = NoStartTime;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<StartTime> for String {
    fn from(time: StartTime) -> Self {
        time.to_string()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;

    #[test]
    fn a_rhythm_holds_its_days() {
        let table = [
            (StartDays::EveryDay, date!(2026 - 02 - 01), true),
            (StartDays::Weekdays, date!(2026 - 02 - 06), true),
            (StartDays::Weekdays, date!(2026 - 02 - 07), false),
            (StartDays::Weekdays, date!(2026 - 02 - 08), false),
            (StartDays::Mondays, date!(2026 - 02 - 02), true),
            (StartDays::Mondays, date!(2026 - 02 - 03), false),
            (StartDays::Sundays, date!(2026 - 02 - 08), true),
            (StartDays::FirstOfMonth, date!(2026 - 03 - 01), true),
            (StartDays::FirstOfMonth, date!(2026 - 03 - 02), false),
            (StartDays::FirstMonday, date!(2026 - 06 - 01), true),
            (StartDays::FirstMonday, date!(2026 - 02 - 02), true),
            (StartDays::FirstMonday, date!(2026 - 02 - 09), false),
        ];
        for (days, day, expected) in table {
            assert_eq!(days.hold(day), expected, "{days:?} on {day}");
        }
    }

    #[test]
    fn a_time_is_written_with_two_digits_each() {
        for good in ["00:00", "08:05", "23:59"] {
            let time = StartTime::parse(good).expect("a time");
            assert_eq!(time.to_string(), good);
        }
        for wrong in [
            "8:00", "24:00", "08:60", "08.00", "", "08:00 ", "+8:00", "0800",
        ] {
            assert_eq!(StartTime::parse(wrong), Err(NoStartTime), "{wrong}");
        }
        let starts: Starts =
            serde_json::from_value(json!({ "days": "first-monday", "at": "07:30" }))
                .expect("a rhythm");
        assert_eq!(starts.days, StartDays::FirstMonday);
        assert_eq!(starts.at.time(), Time::from_hms(7, 30, 0).expect("a time"));
    }
}
