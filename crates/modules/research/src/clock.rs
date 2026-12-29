// SPDX-License-Identifier: Apache-2.0
//! The hour, and the day of the week, somebody chose for a schedule. Both are read on the clock of the project, so a check
//! at eight stays at eight when the clocks there change.

use ever_pinler_local_time::Zone;
use time::{Date, Duration, OffsetDateTime, Time, Weekday};

use crate::tables::schedule;

/// One day, in the minutes an interval is kept in.
pub(crate) const DAY: i32 = 1_440;
/// One week, in the same.
pub(crate) const WEEK: i32 = 7 * DAY;

/// When a schedule runs on the days it runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChosenTime {
    /// What the clock of the project shows.
    pub(crate) time: Time,
    /// The day of the week, where one was chosen.
    pub(crate) weekday: Option<Weekday>,
}

impl ChosenTime {
    /// What was chosen for a stored schedule. None: it repeats by its interval alone.
    pub(crate) fn of(row: &schedule::Model) -> Option<Self> {
        let minute = u16::try_from(row.at_minute?).ok()?;
        let hour = u8::try_from(minute / 60).ok()?;
        let time = Time::from_hms(hour, u8::try_from(minute % 60).ok()?, 0).ok()?;
        let days = [
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ];
        let number = |day: &Weekday| Some(i32::from(day.number_from_monday()));
        let weekday = days.into_iter().find(|day| number(day) == row.on_weekday);
        Some(Self { time, weekday })
    }

    /// The minute of the day it is stored as.
    pub(crate) fn at_minute(self) -> i32 {
        i32::from(self.time.hour()) * 60 + i32::from(self.time.minute())
    }

    /// The day it is stored as: 1 for Monday to 7 for Sunday.
    pub(crate) fn on_weekday(self) -> Option<i32> {
        let day = self.weekday?;
        Some(i32::from(day.number_from_monday()))
    }

    /// The first moment after `now` at which the clock there shows it. None: it is after the last day of the calendar.
    pub(crate) fn first(self, zone: &Zone, now: OffsetDateTime) -> Option<OffsetDateTime> {
        self.after(zone, self.on_its_day(zone.local(now).date())?, DAY, now)
    }

    /// The time after a turn that was due at `due` and runs at `now`: whole intervals of days on, past now. The zone may
    /// be another one than the turn was planned in.
    pub(crate) fn next(
        self,
        zone: &Zone,
        due: OffsetDateTime,
        interval_minutes: i32,
        now: OffsetDateTime,
    ) -> Option<OffsetDateTime> {
        let day = self.on_its_day(zone.local(due).date())?;
        let next = after_days(day, interval_minutes)?;
        self.after(zone, next, interval_minutes, now)
    }

    /// The first moment past `now` on this day, or whole intervals after it.
    fn after(
        self,
        zone: &Zone,
        day: Date,
        interval_minutes: i32,
        now: OffsetDateTime,
    ) -> Option<OffsetDateTime> {
        // A day of the week comes back after a week, never after a day.
        let step = match self.weekday {
            Some(_) => interval_minutes.max(WEEK),
            None => interval_minutes.max(DAY),
        };
        let missed = (zone.local(now).date() - day)
            .max(Duration::ZERO)
            .whole_minutes();
        let turns = i32::try_from(missed / i64::from(step)).ok()?;
        let mut day = after_days(day, turns.checked_mul(step)?)?;
        loop {
            let at = zone.at(day, self.time)?;
            if at > now {
                return Some(at);
            }
            day = after_days(day, step)?;
        }
    }

    /// This day, or the nearest one that is the chosen day of the week.
    fn on_its_day(self, day: Date) -> Option<Date> {
        let Some(weekday) = self.weekday else {
            return Some(day);
        };
        let place = |weekday: Weekday| i64::from(weekday.number_days_from_monday());
        let ahead = (place(weekday) - place(day.weekday())).rem_euclid(7);
        let nearest = if ahead > 3 { ahead - 7 } else { ahead };
        day.checked_add(Duration::days(nearest))
    }
}

/// The day so many minutes of whole days later.
fn after_days(day: Date, minutes: i32) -> Option<Date> {
    day.checked_add(Duration::days(i64::from(minutes / DAY)))
}

#[cfg(test)]
mod tests {
    use time::macros::{datetime, time};

    use super::*;

    fn zone(name: &str) -> Zone {
        Zone::named(name).expect("a zone")
    }

    fn at(time: Time, weekday: Option<Weekday>) -> ChosenTime {
        ChosenTime { time, weekday }
    }

    #[test]
    fn the_first_run_is_the_next_time_the_clock_there_shows_it() {
        // A Monday, 10:00 in Berlin.
        let now = datetime!(2026-03-02 09:00 UTC);
        let berlin = zone("Europe/Berlin");
        for (chosen, first) in [
            (at(time!(10:30), None), datetime!(2026-03-02 09:30 UTC)),
            (at(time!(10:00), None), datetime!(2026-03-03 09:00 UTC)),
            (at(time!(8:00), None), datetime!(2026-03-03 07:00 UTC)),
            (
                at(time!(8:00), Some(Weekday::Monday)),
                datetime!(2026-03-09 07:00 UTC),
            ),
            (
                at(time!(8:00), Some(Weekday::Sunday)),
                datetime!(2026-03-08 07:00 UTC),
            ),
            (
                at(time!(8:00), Some(Weekday::Thursday)),
                datetime!(2026-03-05 07:00 UTC),
            ),
        ] {
            assert_eq!(chosen.first(&berlin, now), Some(first), "{chosen:?}");
        }
        // Where it is still Sunday.
        let chosen = at(time!(23:30), Some(Weekday::Sunday));
        let first = chosen.first(&zone("Pacific/Honolulu"), now);
        assert_eq!(first, Some(datetime!(2026-03-02 09:30 UTC)));
    }

    #[test]
    fn a_turn_keeps_its_hour_when_the_clocks_change_and_skips_what_it_missed() {
        let berlin = zone("Europe/Berlin");
        let daily = at(time!(8:00), None);
        // The clocks go forward in the night to the 29th.
        let due = datetime!(2026-03-28 07:00 UTC);
        let next = daily.next(&berlin, due, DAY, due);
        assert_eq!(next, Some(datetime!(2026-03-29 06:00 UTC)));
        let slept = datetime!(2026-04-02 12:00 UTC);
        let next = daily.next(&berlin, due, DAY, slept);
        assert_eq!(next, Some(datetime!(2026-04-03 06:00 UTC)));
        let every_third = daily.next(&berlin, due, 3 * DAY, slept);
        assert_eq!(every_third, Some(datetime!(2026-04-03 06:00 UTC)));

        let mondays = at(time!(8:00), Some(Weekday::Monday));
        let due = datetime!(2026-03-23 07:00 UTC);
        let next = mondays.next(&berlin, due, 2 * WEEK, due);
        assert_eq!(next, Some(datetime!(2026-04-06 06:00 UTC)));
    }

    #[test]
    fn a_turn_goes_by_the_zone_the_project_has_now() {
        let mondays = at(time!(8:00), Some(Weekday::Monday));
        // Monday at eight in Auckland, where it is still Sunday in Lisbon.
        let due = datetime!(2026-03-01 19:00 UTC);
        let next = mondays.next(&zone("Europe/Lisbon"), due, WEEK, due);
        assert_eq!(next, Some(datetime!(2026-03-09 08:00 UTC)));
    }
}
