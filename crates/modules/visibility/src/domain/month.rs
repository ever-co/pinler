// SPDX-License-Identifier: Apache-2.0
//! A calendar month in UTC, as the cost page and the monthly ceiling count it.

use time::{Date, Month as Name, OffsetDateTime, PrimitiveDateTime, Time};

/// A month, by its first day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Month {
    first: Date,
}

impl Month {
    /// The month a moment falls in.
    pub(crate) fn of(moment: OffsetDateTime) -> Self {
        Self::on(moment.date())
    }

    /// A month written as `YYYY-MM`.
    pub(crate) fn parse(written: &str) -> Option<Self> {
        let (year, month) = written.split_once('-')?;
        if year.len() != 4 || month.len() != 2 {
            return None;
        }
        let year: i32 = year.parse().ok()?;
        let month = Name::try_from(month.parse::<u8>().ok()?).ok()?;
        let first = Date::from_calendar_date(year, month, 1).ok()?;
        Some(Self { first })
    }

    /// The month of a day.
    pub(crate) fn on(day: Date) -> Self {
        Self {
            first: day.replace_day(1).unwrap_or(day),
        }
    }

    /// The month before it; none before the first one there is.
    pub(crate) fn before(self) -> Option<Self> {
        self.first.previous_day().map(Self::on)
    }

    /// Its first day.
    pub(crate) const fn first(self) -> Date {
        self.first
    }

    /// The first day of the month after it.
    pub(crate) fn next(self) -> Date {
        let month = self.first.month().next();
        let year = if month == Name::January {
            self.first.year() + 1
        } else {
            self.first.year()
        };
        Date::from_calendar_date(year, month, 1).unwrap_or(Date::MAX)
    }

    /// Its first moment.
    pub(crate) const fn starts(self) -> OffsetDateTime {
        PrimitiveDateTime::new(self.first, Time::MIDNIGHT).assume_utc()
    }

    /// The first moment of the month after it.
    pub(crate) fn ends(self) -> OffsetDateTime {
        PrimitiveDateTime::new(self.next(), Time::MIDNIGHT).assume_utc()
    }

    /// As `YYYY-MM`.
    pub(crate) fn written(self) -> String {
        format!(
            "{:04}-{:02}",
            self.first.year(),
            u8::from(self.first.month())
        )
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::Month;

    #[test]
    fn a_month_is_read_written_and_ends_where_the_next_starts() {
        let march = Month::of(datetime!(2026-03-17 23:59 UTC));
        assert_eq!(march.first(), date!(2026 - 03 - 01));
        assert_eq!(march.written(), "2026-03");
        assert_eq!(Month::parse("2026-03"), Some(march));
        assert_eq!(march.starts(), datetime!(2026-03-01 00:00 UTC));
        assert_eq!(march.ends(), datetime!(2026-04-01 00:00 UTC));
        let december = Month::parse("2026-12").expect("a month");
        assert_eq!(december.next(), date!(2027 - 01 - 01));
        for wrong in ["2026-13", "2026-3", "26-03", "2026/03", "", "march"] {
            assert_eq!(Month::parse(wrong), None, "{wrong}");
        }
    }
}
