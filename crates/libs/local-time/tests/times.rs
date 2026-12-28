// SPDX-License-Identifier: Apache-2.0
//! Waits and hours over the changes of the clock, against stored cases and over many instants.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at a case it cannot read"
)]

use std::num::NonZeroU16;

use ever_pinler_local_time::{Hours, Place, Wait, Zone, places};
use serde::Deserialize;
use time::format_description::well_known::Rfc3339;
use time::macros::{date, datetime, format_description, time};
use time::{Duration, OffsetDateTime, Time, Weekday};

#[derive(Deserialize)]
struct Case {
    name: String,
    zone: String,
    from: String,
    wait: Asked,
    end: String,
    shown: String,
}

/// The wait of a case. `work`: it goes on in the hours of work only.
#[derive(Deserialize)]
struct Asked {
    hours: Option<u16>,
    days: Option<NonZeroU16>,
    weekday: Option<String>,
    day: Option<u8>,
    at: Option<String>,
    #[serde(default)]
    work: bool,
}

impl Asked {
    fn wait(&self) -> Wait {
        let clock = format_description!("[hour]:[minute]");
        let at = self
            .at
            .as_ref()
            .map(|at| Time::parse(at, clock).expect("a time"));
        if let Some(hours) = self.hours {
            return Wait::Hours(hours);
        }
        if let Some(days) = self.days {
            return Wait::Days(days, at);
        }
        let at = at.expect("a time");
        match (&self.weekday, self.day) {
            (Some(day), _) => Wait::Weekday(day.parse().expect("a day"), at),
            (None, Some(day)) => Wait::DayOfMonth(day, at),
            (None, None) => panic!("a case without a wait"),
        }
    }
}

fn instant(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).expect("an instant")
}

fn zone(name: &str) -> Zone {
    Zone::named(name).expect("a zone")
}

fn shown(zone: &Zone, instant: OffsetDateTime) -> String {
    let shown = format_description!("[weekday] [hour]:[minute]");
    zone.local(instant).format(shown).expect("a text")
}

#[test]
fn the_stored_cases_over_both_changes_of_the_clock() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("cases.json")).expect("the cases");
    assert_eq!(cases.len(), 27);
    for case in cases {
        let (zone, from) = (zone(&case.zone), instant(&case.from));
        let name = format!("{}, {}", zone.place(), case.name);
        let mut end = case.wait.wait().end(&zone, from).expect("an end");
        if case.wait.work {
            end = Hours::AT_WORK.next(&zone, end).expect("an opening");
        }
        assert_eq!(end, instant(&case.end), "{name}");
        assert_eq!(shown(&zone, end), case.shown, "{name}");
    }
}

/// Numbers that look like chance and are the same in every run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }

    fn time(&mut self) -> Time {
        let minutes = i64::try_from(self.below(24 * 60)).expect("a number");
        Time::MIDNIGHT + Duration::minutes(minutes)
    }

    fn weekday(&mut self) -> Weekday {
        let days = u8::try_from(self.below(7)).expect("a number");
        Weekday::Monday.nth_next(days)
    }

    fn wait(&mut self) -> Wait {
        let number = u16::try_from(self.below(400)).expect("a number");
        match self.below(5) {
            0 => Wait::Hours(number),
            1 => Wait::Days(NonZeroU16::MIN.saturating_add(number), None),
            2 => Wait::Days(NonZeroU16::MIN.saturating_add(number), Some(self.time())),
            3 => Wait::Weekday(self.weekday(), self.time()),
            _ => Wait::DayOfMonth(u8::try_from(number % 31 + 1).expect("a day"), self.time()),
        }
    }

    fn hours(&mut self) -> Hours {
        loop {
            let days: Vec<_> = (0..=self.below(3)).map(|_| self.weekday()).collect();
            if let Some(hours) = Hours::new(days, self.time(), self.time()) {
                return hours;
            }
        }
    }
}

#[test]
fn never_earlier_than_asked_and_never_outside_the_hours() {
    let zones: Vec<_> = places().iter().map(|place| zone(&place.zone)).collect();
    let mut numbers = Numbers(0x2027_0328);
    let first = datetime!(1990-01-01 00:00 UTC);
    let seconds = (datetime!(2060-01-01 00:00 UTC) - first).whole_seconds();
    let seconds = u64::try_from(seconds).expect("a number");
    for _ in 0..100_000 {
        let place = usize::try_from(numbers.below(zones.len() as u64)).expect("a place");
        let zone = &zones[place];
        let after = i64::try_from(numbers.below(seconds)).expect("a number");
        let from = first + Duration::seconds(after);
        let (wait, hours) = (numbers.wait(), numbers.hours());
        let case = || format!("{} {from} {wait:?} {hours:?}", zone.name());
        let end = wait.end(zone, from).unwrap_or_else(|| panic!("{}", case()));
        assert!(end >= from, "{}", case());
        let next = hours.next(zone, end);
        let next = next.unwrap_or_else(|| panic!("{}", case()));
        assert!(next >= end, "{}", case());
        assert!(hours.hold(zone, next), "{}", case());
    }
}

/// Walks minute by minute over the two weeks around each change of the clock.
#[test]
fn between_an_instant_and_the_next_one_inside_nothing_was_open() {
    let mut numbers = Numbers(7);
    for (name, change) in [
        ("Europe/Lisbon", datetime!(2027-03-28 01:00 UTC)),
        ("Europe/Lisbon", datetime!(2027-10-31 01:00 UTC)),
        ("America/New_York", datetime!(2027-03-14 07:00 UTC)),
        ("America/New_York", datetime!(2027-11-07 06:00 UTC)),
        // Half an hour, and a clock that jumps over midnight.
        ("Australia/Lord_Howe", datetime!(2027-10-02 15:30 UTC)),
        ("Africa/Cairo", datetime!(2027-04-29 22:00 UTC)),
        // A whole day that did not exist.
        ("Pacific/Apia", datetime!(2011-12-30 10:00 UTC)),
    ] {
        let zone = zone(name);
        for _ in 0..40 {
            let hours = numbers.hours();
            let mut minute = change - Duration::days(1);
            while minute < change + Duration::days(1) {
                let next = hours.next(&zone, minute).expect("an opening");
                while minute < next {
                    assert!(!hours.hold(&zone, minute), "{name} {minute} {hours:?}");
                    minute += Duration::minutes(1);
                }
                minute += Duration::minutes(1);
            }
        }
    }
}

#[test]
fn hours_the_clock_jumps_over_or_shows_twice() {
    let lisbon = zone("Europe/Lisbon");
    let sundays = |from, until| Hours::new([Weekday::Sunday], from, until).expect("hours");
    let saturday = datetime!(2027-03-27 12:00 UTC);
    // Between 01:00 and 02:00 there is nothing on that day, so it is the Sunday after.
    let skipped = sundays(time!(01:00), time!(02:00)).next(&lisbon, saturday);
    assert_eq!(skipped, Some(datetime!(2027-04-04 00:00 UTC)));
    // Open from 01:30, which does not exist: the clock shows 02:00 as its first time inside.
    let begun = sundays(time!(01:30), time!(05:00)).next(&lisbon, saturday);
    assert_eq!(begun, Some(datetime!(2027-03-28 01:00 UTC)));
    // The clock shows 01:30 at 00:30 and at 01:30. After the first half hour it is closed until the second.
    let twice = sundays(time!(01:30), time!(02:00));
    for (from, expected) in [
        (
            datetime!(2027-10-30 12:00 UTC),
            datetime!(2027-10-31 00:30 UTC),
        ),
        (
            datetime!(2027-10-31 01:10 UTC),
            datetime!(2027-10-31 01:30 UTC),
        ),
    ] {
        assert_eq!(twice.next(&lisbon, from), Some(expected));
    }
}

#[test]
fn hours_end_before_their_last_instant() {
    let utc = Zone::UTC;
    let friday = |time| date!(2027 - 03 - 26).with_time(time).assume_utc();
    let hours = Hours::AT_WORK;
    assert!(hours.hold(&utc, friday(time!(08:00))));
    assert!(!hours.hold(&utc, friday(time!(07:59:59))));
    assert!(hours.hold(&utc, friday(time!(17:59:59.999))));
    assert!(!hours.hold(&utc, friday(time!(18:00))));
    let evening = Hours::new([Weekday::Friday], time!(20:00), Time::MIDNIGHT);
    let evening = evening.expect("hours");
    assert!(evening.hold(&utc, friday(time!(23:59:59))));
    assert!(!evening.hold(&utc, friday(time!(00:00))));
    assert_eq!(
        Hours::ANY.next(&utc, friday(time!(03:00))),
        Some(friday(time!(03:00)))
    );
}

#[test]
fn hours_need_a_day_and_an_end_after_their_beginning() {
    let monday = [Weekday::Monday];
    assert_eq!(Hours::new([], time!(08:00), time!(18:00)), None);
    assert_eq!(Hours::new(monday, time!(18:00), time!(08:00)), None);
    assert_eq!(Hours::new(monday, time!(08:00), time!(08:00)), None);
    let all = Weekday::Monday;
    let all = (0..7).map(|days| all.nth_next(days));
    assert_eq!(
        Hours::new(all, Time::MIDNIGHT, Time::MIDNIGHT),
        Some(Hours::ANY)
    );
}

#[test]
fn narrower_hours_are_within_and_wider_ones_are_not() {
    let work = Hours::AT_WORK;
    let hours = |days: &[Weekday], from, until| {
        Hours::new(days.iter().copied(), from, until).expect("hours")
    };
    let monday = [Weekday::Monday];
    let weekend = [Weekday::Monday, Weekday::Saturday];
    assert!(work.are_within(&work) && work.are_within(&Hours::ANY));
    assert!(hours(&monday, time!(09:00), time!(17:00)).are_within(&work));
    for wider in [
        Hours::ANY,
        hours(&monday, time!(07:59), time!(17:00)),
        hours(&monday, time!(09:00), time!(18:01)),
        hours(&monday, time!(09:00), Time::MIDNIGHT),
        hours(&weekend, time!(09:00), time!(17:00)),
    ] {
        assert!(!wider.are_within(&work), "{wider:?}");
    }
}

#[test]
fn a_wait_for_a_day_begins_anew_once_its_time_is_over() {
    let monday = datetime!(2027-03-29 09:00 UTC);
    let until = |wait: Wait, from| wait.end(&Zone::UTC, from);
    let at_nine = Wait::Weekday(Weekday::Monday, time!(09:00));
    assert_eq!(
        until(at_nine, monday),
        Some(datetime!(2027-04-05 09:00 UTC))
    );
    let on_the_29th = Wait::DayOfMonth(29, time!(09:00));
    assert_eq!(
        until(on_the_29th, monday),
        Some(datetime!(2027-04-29 09:00 UTC))
    );
    for no_day in [0, 32, 255] {
        assert_eq!(until(Wait::DayOfMonth(no_day, time!(09:00)), monday), None);
    }
    assert_eq!(until(Wait::Hours(0), monday), Some(monday));
}

#[test]
fn the_list_names_every_place_once_and_no_distance_to_utc() {
    let places = places();
    assert!(places.len() > 300, "{}", places.len());
    let place = |zone: &str| places.iter().find(|place| place.zone == zone);
    let expected = |zone: &str, place: &str, country: &str| Place {
        zone: zone.to_owned(),
        place: place.to_owned(),
        country: country.to_owned(),
    };
    for (zone, name, country) in [
        ("Europe/Lisbon", "Lisbon", "PT"),
        ("America/New_York", "New York", "US"),
        ("America/Argentina/Buenos_Aires", "Buenos Aires", "AR"),
        ("Asia/Kathmandu", "Kathmandu", "NP"),
    ] {
        assert_eq!(place(zone), Some(&expected(zone, name, country)));
    }
    for hidden in [
        "UTC",
        "Etc/UTC",
        "Etc/GMT+5",
        "EST",
        "US/Eastern",
        "Asia/Katmandu",
    ] {
        assert_eq!(place(hidden), None);
    }
    for one in &places {
        assert_eq!(zone(&one.zone).name(), one.zone);
        assert!(one.place.starts_with(char::is_alphabetic), "{one:?}");
        assert_eq!(one.country.len(), 2, "{one:?}");
    }
    let names = places.iter().map(|place| &place.place);
    assert!(names.is_sorted());
}

#[test]
fn a_name_finds_its_zone_or_none() {
    for (written, name, place) in [
        ("Europe/Lisbon", "Europe/Lisbon", "Lisbon"),
        ("europe/lisbon", "Europe/Lisbon", "Lisbon"),
        ("US/Eastern", "America/New_York", "New York"),
        ("Asia/Katmandu", "Asia/Kathmandu", "Kathmandu"),
        ("UTC", "UTC", "UTC"),
        ("Etc/UTC", "UTC", "UTC"),
    ] {
        let zone = zone(written);
        assert_eq!((zone.name(), zone.place().as_str()), (name, place));
    }
    let long = "a".repeat(100_000);
    for unknown in [
        "",
        " ",
        "/",
        "Lisbon",
        "+01:00",
        "Etc/GMT+5",
        "Etc/Unknown",
        "Factory",
        "../UTC",
        "\0",
        &long,
    ] {
        assert_eq!(Zone::named(unknown), None, "{unknown:.20}");
    }
}

#[test]
fn the_ends_of_the_calendar_break_nothing() {
    let last = datetime!(9999-12-31 23:59:59 UTC);
    let first = datetime!(-9999-01-01 00:00 UTC);
    for name in [
        "Europe/Lisbon",
        "Pacific/Kiritimati",
        "Pacific/Pago_Pago",
        "UTC",
    ] {
        let zone = zone(name);
        for edge in [first, last] {
            assert_eq!(zone.local(edge), edge);
            for wait in [
                Wait::Hours(u16::MAX),
                Wait::Days(NonZeroU16::MAX, None),
                Wait::Weekday(Weekday::Monday, time!(09:00)),
                Wait::DayOfMonth(31, time!(09:00)),
            ] {
                let end = wait.end(&zone, edge);
                assert!(end.is_none_or(|end| end >= edge), "{name} {edge} {wait:?}");
                assert!(end.is_some() || edge == last, "{name} {edge} {wait:?}");
            }
            let next = Hours::AT_WORK.next(&zone, edge);
            assert!(next.is_none_or(|next| next >= edge), "{name} {edge}");
        }
    }
}
