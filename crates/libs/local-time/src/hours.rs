// SPDX-License-Identifier: Apache-2.0
//! The days and hours in which something may go to a person.

use std::iter::successors;

use time::macros::time;
use time::{Duration, OffsetDateTime, Time, Weekday};

use crate::Zone;

/// The clock can jump over the one opening of a week, so the search goes on for a second one.
const DAYS_AHEAD: usize = 15;

/// Hours of the day on some days of the week, by the clock where the person is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hours {
    /// From Monday on.
    days: [bool; 7],
    from: Time,
    /// None: until the day ends.
    until: Option<Time>,
}

impl Hours {
    /// At any time.
    pub const ANY: Self = Self {
        days: [true; 7],
        from: Time::MIDNIGHT,
        until: None,
    };

    /// Monday to Friday, 8 to 18.
    pub const AT_WORK: Self = Self {
        days: [true, true, true, true, true, false, false],
        from: time!(08:00),
        until: Some(time!(18:00)),
    };

    /// The first instant is inside, the last one is not. Midnight as the end is the end of the day. None: there is no
    /// day, or the end is not after the beginning.
    pub fn new(days: impl IntoIterator<Item = Weekday>, from: Time, until: Time) -> Option<Self> {
        let mut chosen = [false; 7];
        for day in days {
            chosen[place_of(day)] = true;
        }
        let until = (until != Time::MIDNIGHT).then_some(until);
        let is_open = chosen.contains(&true) && until.is_none_or(|until| until > from);
        is_open.then_some(Self {
            days: chosen,
            from,
            until,
        })
    }

    /// Whether these hours are nowhere longer than the others.
    #[must_use]
    pub fn are_within(&self, others: &Self) -> bool {
        let mut days = self.days.iter().zip(others.days);
        let ends_before = match (self.until, others.until) {
            (_, None) => true,
            (None, Some(_)) => false,
            (Some(until), Some(limit)) => until <= limit,
        };
        ends_before && self.from >= others.from && days.all(|(day, allowed)| allowed || !day)
    }

    /// Whether this instant is inside, by the clock there.
    #[must_use]
    pub fn hold(&self, zone: &Zone, instant: OffsetDateTime) -> bool {
        let local = zone.local(instant);
        let time = local.time();
        self.days[place_of(local.weekday())]
            && time >= self.from
            && self.until.is_none_or(|until| time < until)
    }

    /// This instant when it is inside, or else the first one after it that is. None: it is after the year 9999.
    pub fn next(&self, zone: &Zone, instant: OffsetDateTime) -> Option<OffsetDateTime> {
        if self.hold(zone, instant) {
            return Some(instant);
        }
        let days = successors(Some(zone.local(instant).date()), |day| day.next_day());
        let days = days.take(DAYS_AHEAD);
        let openings = days.flat_map(|day| zone.moments(day, self.from));
        // A jump of the clock can lead into the hours, past their beginning.
        let last = instant.saturating_add(Duration::days(15));
        let jumps = zone.jumps(instant).take_while(|jump| *jump <= last);
        let moments = openings.chain(jumps);
        moments
            .filter(|moment| *moment > instant && self.hold(zone, *moment))
            .min()
    }
}

fn place_of(day: Weekday) -> usize {
    usize::from(day.number_days_from_monday())
}
