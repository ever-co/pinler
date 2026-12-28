// SPDX-License-Identifier: Apache-2.0
//! A day as a source counts it.

use std::borrow::Cow;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use time::macros::format_description;
use time::{Date, Duration};

/// A day as the source counts it, written `YYYY-MM-DD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(pub Date);

impl Day {
    /// The day a text names, or `None` for anything but `YYYY-MM-DD`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let format = format_description!("[year]-[month]-[day]");
        let well_formed = text.len() == 10;
        let date = Date::parse(text, &format).ok().filter(|_| well_formed);
        date.map(Self)
    }

    /// The day after.
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(Duration::DAY))
    }

    /// The day before.
    #[must_use]
    pub fn previous(self) -> Self {
        Self(self.0.saturating_sub(Duration::DAY))
    }

    /// This many days earlier.
    #[must_use]
    pub fn minus(self, days: u32) -> Self {
        Self(self.0.saturating_sub(Duration::days(i64::from(days))))
    }

    /// This many days later.
    #[must_use]
    pub fn plus(self, days: u32) -> Self {
        Self(self.0.saturating_add(Duration::days(i64::from(days))))
    }

    /// How many days lie from this day to a later one: 0 for the same day, negative for an earlier one.
    #[must_use]
    pub fn days_to(self, later: Self) -> i64 {
        (later.0 - self.0).whole_days()
    }
}

impl std::fmt::Display for Day {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (year, month, day) = (self.0.year(), u8::from(self.0.month()), self.0.day());
        write!(formatter, "{year:04}-{month:02}-{day:02}")
    }
}

impl Serialize for Day {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = Cow::<str>::deserialize(deserializer)?;
        let wrong = || serde::de::Error::custom(format!("{text} is no day of the form YYYY-MM-DD"));
        Self::parse(&text).ok_or_else(wrong)
    }
}

impl schemars::JsonSchema for Day {
    fn schema_name() -> Cow<'static, str> {
        "Day".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "format": "date" })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::Day;

    #[test]
    fn a_day_is_written_as_year_month_day() {
        let day = Day(date!(2026 - 03 - 02));
        assert_eq!(day.to_string(), "2026-03-02");
        assert_eq!(Day::parse("2026-03-02"), Some(day));
        for wrong in [
            "2026-3-2",
            "2026-02-30",
            "02.03.2026",
            "",
            "2026-03-02T00:00:00Z",
        ] {
            assert_eq!(Day::parse(wrong), None, "{wrong}");
        }
        let json = serde_json::to_value(day).expect("json");
        assert_eq!(json, serde_json::json!("2026-03-02"));
        let back: Day = serde_json::from_value(json).expect("a day");
        assert_eq!(back, day);
    }

    #[test]
    fn days_count_across_months_and_years() {
        let day = Day(date!(2026 - 01 - 01));
        assert_eq!(day.previous(), Day(date!(2025 - 12 - 31)));
        assert_eq!(day.minus(31).next(), Day(date!(2025 - 12 - 02)));
        assert_eq!(day.plus(59), Day(date!(2026 - 03 - 01)));
        assert_eq!(day.days_to(day.plus(59)), 59);
    }
}
