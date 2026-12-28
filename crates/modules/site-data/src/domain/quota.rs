// SPDX-License-Identifier: Apache-2.0
//! The quota of index checks: how many a connection may still ask today and this minute, and who may ask them.
//!
//! A source allows some inspections per property and day and per minute. A fifth of the day is kept for people,
//! agents and other modules until 18:00 UTC; after that the rest is open to the module's own checks.

use time::{Duration, OffsetDateTime, Time};

/// The share of the day kept for people, in percent.
const KEPT_PERCENT: u32 = 20;
/// From this hour, UTC, the share kept for people is open to the own checks.
const OPEN_FROM_HOUR: u8 = 18;
/// The module's own checks look at a page at most this often.
pub(crate) const OWN_CHECK_EVERY: Duration = Duration::days(7);

/// Who asks for a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asker {
    /// A person, an agent or another module.
    People,
    /// The module's own schedule.
    Own,
}

/// The use of one connection's quota on one UTC day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Used {
    /// Every inspection asked today.
    pub(crate) all: u32,
    /// Those asked by people, agents and other modules.
    pub(crate) by_people: u32,
}

/// The inspections of a day kept for people.
#[must_use]
pub(crate) const fn kept_for_people(per_day: u32) -> u32 {
    per_day.saturating_mul(KEPT_PERCENT) / 100
}

/// How many more inspections `asker` may ask today, at `now`.
#[must_use]
pub(crate) fn room_today(per_day: u32, used: Used, asker: Asker, now: OffsetDateTime) -> u32 {
    let left = per_day.saturating_sub(used.all);
    let open_to_all = now.time() >= Time::MIDNIGHT + Duration::hours(OPEN_FROM_HOUR.into());
    if asker == Asker::People || open_to_all {
        return left;
    }
    let still_kept = kept_for_people(per_day).saturating_sub(used.by_people);
    left.saturating_sub(still_kept)
}

/// The start of the next UTC day.
#[must_use]
pub(crate) fn next_day(now: OffsetDateTime) -> OffsetDateTime {
    let midnight = now.replace_time(Time::MIDNIGHT);
    midnight + Duration::days(1)
}

/// The start of the next minute.
#[must_use]
pub(crate) fn next_minute(now: OffsetDateTime) -> OffsetDateTime {
    let whole = now.replace_nanosecond(0).unwrap_or(now);
    let whole = whole.replace_second(0).unwrap_or(whole);
    whole + Duration::minutes(1)
}

/// The evening of `now`'s day, when the share kept for people opens to the own checks.
fn evening(now: OffsetDateTime) -> OffsetDateTime {
    now.replace_time(Time::MIDNIGHT) + Duration::hours(OPEN_FROM_HOUR.into())
}

/// When the index job of a connection runs next, from the soonest page people asked for and the soonest own check
/// due, or nothing when no page waits. A run takes as many pages as a minute allows, so the next one is a minute on.
#[must_use]
pub(crate) fn next_run(
    now: OffsetDateTime,
    per_day: u32,
    used: Used,
    people_due: Option<OffsetDateTime>,
    own_due: Option<OffsetDateTime>,
) -> Option<OffsetDateTime> {
    let soonest = next_minute(now);
    let tomorrow = next_day(now);
    let people_start = if room_today(per_day, used, Asker::People, now) > 0 {
        soonest
    } else {
        tomorrow
    };
    let own_start = if room_today(per_day, used, Asker::Own, now) > 0 {
        soonest
    } else if now < evening(now) && room_today(per_day, used, Asker::People, now) > 0 {
        evening(now)
    } else {
        tomorrow
    };
    let people = people_due.map(|due| due.max(people_start));
    let own = own_due.map(|due| due.max(own_start));
    match (people, own) {
        (Some(one), Some(other)) => Some(one.min(other)),
        (one, other) => one.or(other),
    }
}

/// How many of `asked` fit today, the rest going to the next day.
#[must_use]
pub(crate) fn split(asked: u32, room: u32) -> (u32, u32) {
    let today = asked.min(room);
    (today, asked - today)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const MORNING: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);
    const EVENING: OffsetDateTime = datetime!(2026-03-02 18:00 UTC);

    #[test]
    fn a_fifth_of_the_day_is_kept_for_people_until_six_in_the_evening() {
        assert_eq!(kept_for_people(2_000), 400);
        let fresh = Used::default();
        assert_eq!(room_today(2_000, fresh, Asker::People, MORNING), 2_000);
        assert_eq!(room_today(2_000, fresh, Asker::Own, MORNING), 1_600);
        assert_eq!(
            room_today(2_000, fresh, Asker::Own, EVENING),
            2_000,
            "open to own checks from 18:00"
        );
    }

    #[test]
    fn what_people_used_counts_against_what_was_kept_for_them() {
        let used = Used {
            all: 1_000,
            by_people: 300,
        };
        assert_eq!(
            room_today(2_000, used, Asker::Own, MORNING),
            900,
            "1,000 left, 100 still kept"
        );
        let used = Used {
            all: 1_900,
            by_people: 500,
        };
        assert_eq!(
            room_today(2_000, used, Asker::Own, MORNING),
            100,
            "people used more than kept"
        );
        assert_eq!(room_today(2_000, used, Asker::People, MORNING), 100);
        let full = Used {
            all: 2_000,
            by_people: 0,
        };
        assert_eq!(room_today(2_000, full, Asker::People, MORNING), 0);
    }

    #[test]
    fn asks_past_the_quota_go_to_the_next_day() {
        assert_eq!(split(100, 2_000), (100, 0));
        assert_eq!(split(100, 0), (0, 100));
        assert_eq!(split(2_100, 2_000), (2_000, 100));
        assert_eq!(next_day(EVENING), datetime!(2026-03-03 00:00 UTC));
        assert_eq!(
            next_minute(datetime!(2026-03-02 09:00:30.5 UTC)),
            datetime!(2026-03-02 09:01 UTC)
        );
    }

    #[test]
    fn the_next_run_waits_for_the_quota_that_pages_need() {
        let fresh = Used::default();
        let minute = datetime!(2026-03-02 09:01 UTC);
        assert_eq!(
            next_run(MORNING, 2_000, fresh, Some(MORNING), None),
            Some(minute)
        );
        assert_eq!(next_run(MORNING, 2_000, fresh, None, None), None);
        let own_used = Used {
            all: 1_600,
            by_people: 0,
        };
        let evening = datetime!(2026-03-02 18:00 UTC);
        assert_eq!(
            next_run(MORNING, 2_000, own_used, None, Some(MORNING)),
            Some(evening)
        );
        assert_eq!(
            next_run(MORNING, 2_000, own_used, Some(MORNING), Some(MORNING)),
            Some(minute)
        );
        let full = Used {
            all: 2_000,
            by_people: 400,
        };
        let tomorrow = datetime!(2026-03-03 00:00 UTC);
        assert_eq!(
            next_run(MORNING, 2_000, full, Some(MORNING), Some(MORNING)),
            Some(tomorrow)
        );
        assert_eq!(
            next_run(MORNING, 2_000, fresh, Some(tomorrow), None),
            Some(tomorrow)
        );
    }
}
