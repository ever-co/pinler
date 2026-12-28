// SPDX-License-Identifier: Apache-2.0
//! The days of an overview: which ones it is about, and when each begins in the time zone it is read in.
//!
//! A day has 23 or 25 hours where the clock changes, so every day is cut by the rules of its zone and never by adding
//! 24 hours. The day that is still running is left out. The period before has the same number of days.

use ever_pinler_core::span::Span;
use ever_pinler_site_data_api::figures::DayRange;
use jiff::Timestamp;
use jiff::civil;
use jiff::tz::TimeZone;
use serde::Deserialize;
use time::{Date, Duration, Month, OffsetDateTime};

/// The setting of the module that names the zone.
pub(crate) const SETTING: &str = "time_zone";
/// The name of the zone nobody chose.
pub(crate) const UTC: &str = "UTC";

/// The settings of the module.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Settings {
    #[serde(default)]
    time_zone: Option<String>,
}

impl Settings {
    /// The zone these settings name. A name nobody knows is UTC, and the log says so.
    pub(crate) fn zone(&self) -> Zone {
        let named = self.time_zone.as_deref().map(str::trim);
        let Some(name) = named.filter(|name| !name.is_empty()) else {
            return Zone::utc();
        };
        Zone::named(name).unwrap_or_else(|| {
            tracing::warn!(
                zone = name,
                "nobody knows this time zone, so the overview counts in UTC"
            );
            Zone::utc()
        })
    }
}

/// A time zone with its name.
#[derive(Debug, Clone)]
pub(crate) struct Zone {
    pub(crate) name: String,
    rules: TimeZone,
}

impl Zone {
    pub(crate) fn utc() -> Self {
        Self {
            name: UTC.to_owned(),
            rules: TimeZone::UTC,
        }
    }

    /// The zone of this name, such as `Europe/Sofia`, written as the list of zones writes it.
    pub(crate) fn named(name: &str) -> Option<Self> {
        let rules = TimeZone::get(name).ok()?;
        let name = rules.iana_name()?.to_owned();
        Some(Self { name, rules })
    }

    /// The day it is here at a moment.
    fn day_at(&self, moment: OffsetDateTime) -> Option<Date> {
        let moment = Timestamp::from_second(moment.unix_timestamp()).ok()?;
        let day = moment.to_zoned_datetime(self.rules.clone()).date();
        let month = Month::try_from(u8::try_from(day.month()).ok()?).ok()?;
        let of_month = u8::try_from(day.day()).ok()?;
        Date::from_calendar_date(i32::from(day.year()), month, of_month).ok()
    }

    /// The first moment of a day here. Where the clock skips midnight, that is the moment it skips to.
    fn start_of(&self, day: Date) -> Option<OffsetDateTime> {
        let (year, month, of_month) = day.to_calendar_date();
        let year = i16::try_from(year).ok()?;
        let month = i8::try_from(u8::from(month)).ok()?;
        let day = civil::Date::new(year, month, i8::try_from(of_month).ok()?).ok()?;
        let start = day.to_zoned_datetime(self.rules.clone()).ok()?;
        OffsetDateTime::from_unix_timestamp(start.timestamp().as_second()).ok()
    }
}

/// A number of whole days up to yesterday, and as many before them.
#[derive(Debug, Clone)]
pub(crate) struct Period {
    pub(crate) zone: Zone,
    /// The first day of the period.
    pub(crate) from: Date,
    /// Its last one: yesterday.
    pub(crate) to: Date,
    /// Every day of the period before and of the period, the oldest first.
    days: Vec<(Date, Span)>,
    /// How many days the period has.
    count: usize,
}

impl Period {
    /// The last `count` whole days in a zone. Nothing at the ends of the calendar.
    pub(crate) fn ending_before(now: OffsetDateTime, count: u16, zone: Zone) -> Option<Self> {
        let today = zone.day_at(now)?;
        let back = |days: i64| today.checked_sub(Duration::days(days));
        let length = i64::from(count);
        let (from, to) = (back(length)?, back(1)?);
        let mut days = Vec::with_capacity(usize::from(count) * 2);
        let mut start = zone.start_of(back(2 * length)?)?;
        for place in (0..2 * length).rev() {
            let next = zone.start_of(back(place)?)?;
            days.push((back(place + 1)?, Span::new(start, next)));
            start = next;
        }
        Some(Self {
            zone,
            from,
            to,
            days,
            count: usize::from(count),
        })
    }

    /// How many days the period has.
    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// Every day of both periods, the oldest first, as days of the calendar.
    pub(crate) fn each_day(&self) -> Vec<DayRange> {
        let days = self.days.iter();
        days.map(|(day, _)| DayRange::new(*day, *day)).collect()
    }

    /// Every day of both periods, the oldest first, as time.
    pub(crate) fn each_span(&self) -> Vec<Span> {
        self.days.iter().map(|(_, span)| *span).collect()
    }

    /// The period before and the period, as days of the calendar.
    pub(crate) fn both(&self) -> Vec<DayRange> {
        let before = DayRange::new(self.days[0].0, self.days[self.count - 1].0);
        vec![before, DayRange::new(self.from, self.to)]
    }

    /// The period before and the period, as time.
    pub(crate) fn both_spans(&self) -> Vec<Span> {
        let (before, now) = self.days.split_at(self.count);
        [before, now].into_iter().filter_map(whole).collect()
    }

    /// The days of both periods in their order, each with its place.
    pub(crate) fn dates(&self) -> impl Iterator<Item = Date> {
        self.days.iter().map(|(day, _)| *day)
    }
}

/// The time from the first of these days to the last.
fn whole(days: &[(Date, Span)]) -> Option<Span> {
    let (first, last) = days.first().zip(days.last())?;
    Some(Span::new(first.1.from, last.1.until))
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    fn zone(name: &str) -> Zone {
        Zone::named(name).expect("a zone")
    }

    fn hours(period: &Period) -> Vec<(Date, i64)> {
        let days = period.days.iter();
        days.map(|(day, span)| (*day, (span.until - span.from).whole_hours()))
            .collect()
    }

    /// The clocks of Sofia went forward on 29 March 2026 and back on 25 October; those of New York on 8 March and
    /// 1 November.
    #[test]
    fn a_day_is_as_long_as_the_clock_of_its_zone_makes_it() {
        let spring = datetime!(2026-03-30 12:00 UTC);
        let sofia = Period::ending_before(spring, 2, zone("Europe/Sofia")).expect("days");
        let expected = [
            (date!(2026 - 03 - 26), 24),
            (date!(2026 - 03 - 27), 24),
            (date!(2026 - 03 - 28), 24),
            (date!(2026 - 03 - 29), 23),
        ];
        assert_eq!(hours(&sofia), expected);
        let both = sofia.both_spans();
        assert_eq!(both[0].from, datetime!(2026-03-25 22:00 UTC));
        assert_eq!(both[0].until, datetime!(2026-03-27 22:00 UTC));
        assert_eq!(both[1].until, datetime!(2026-03-29 21:00 UTC));

        let autumn = datetime!(2026-11-02 12:00 UTC);
        let new_york = Period::ending_before(autumn, 1, zone("America/New_York")).expect("days");
        let expected = [(date!(2026 - 10 - 31), 24), (date!(2026 - 11 - 01), 25)];
        assert_eq!(hours(&new_york), expected);
        assert_eq!(
            new_york.each_span()[1].from,
            datetime!(2026-11-01 04:00 UTC)
        );
        assert_eq!(
            new_york.each_span()[1].until,
            datetime!(2026-11-02 05:00 UTC)
        );
    }

    /// In the same moment it is another day elsewhere, so yesterday is another day too.
    #[test]
    fn the_last_day_is_yesterday_where_the_reader_is() {
        let late = datetime!(2026-03-02 22:30 UTC);
        let last = |name: &str| {
            let period = Period::ending_before(late, 7, zone(name)).expect("days");
            (period.from, period.to)
        };
        assert_eq!(last("UTC"), (date!(2026 - 02 - 23), date!(2026 - 03 - 01)));
        let sofia = (date!(2026 - 02 - 24), date!(2026 - 03 - 02));
        assert_eq!(last("Europe/Sofia"), sofia);
        let kiritimati = (date!(2026 - 02 - 24), date!(2026 - 03 - 02));
        assert_eq!(last("Pacific/Kiritimati"), kiritimati);
        let honolulu = (date!(2026 - 02 - 23), date!(2026 - 03 - 01));
        assert_eq!(last("Pacific/Honolulu"), honolulu);
    }

    /// The clocks of Havana skip midnight, so that day begins at one o'clock.
    #[test]
    fn a_day_without_a_midnight_begins_where_the_clock_goes_on() {
        let havana = zone("America/Havana");
        let start = havana.start_of(date!(2024 - 03 - 10));
        assert_eq!(start, Some(datetime!(2024-03-10 05:00 UTC)));
    }

    #[test]
    fn both_periods_follow_each_other_and_have_the_same_days() {
        for count in [7, 30, 90] {
            let now = datetime!(2026-04-12 07:00 UTC);
            let period = Period::ending_before(now, count, zone("Europe/Sofia")).expect("days");
            let days = period.each_day();
            assert_eq!(days.len(), usize::from(count) * 2);
            assert!(Span::whole(&period.each_span()).is_some(), "no gap");
            let both = period.both();
            assert_eq!(both[0].days(), both[1].days());
            assert_eq!(both[0].to.next_day(), Some(both[1].from));
            assert_eq!(both[1], DayRange::new(period.from, period.to));
            assert_eq!(both[0].from, days[0].from);
            assert_eq!(both[1].days(), i64::from(count));
        }
    }

    #[test]
    fn a_name_nobody_knows_is_utc() {
        let named = |name: Option<&str>| {
            let settings = Settings {
                time_zone: name.map(str::to_owned),
            };
            settings.zone().name
        };
        assert_eq!(named(None), "UTC");
        assert_eq!(named(Some("  ")), "UTC");
        assert_eq!(named(Some("Europe/Atlantis")), "UTC");
        assert_eq!(named(Some(" europe/sofia ")), "Europe/Sofia");
    }
}
