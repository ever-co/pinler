// SPDX-License-Identifier: Apache-2.0
//! When each pair is asked.
//!
//! A pair with `k` samples a day has the cycle `24 h / k`. Its samples fall at `offset + i * cycle` from midnight UTC,
//! where the offset is a stable hash of the pair modulo the cycle, so the pairs of a project do not all start at once.
//! The slots of the next 24 hours are planned ahead and planned again every few minutes, which adds what is new and
//! takes back what is no longer wanted. A pair that was never asked is asked at once. A sample stays at least three
//! quarters of a cycle after the one before it, so a first answer, or a change of samples a day, never asks twice in a
//! row.

use std::collections::BTreeSet;

use time::{Duration, OffsetDateTime, Time, UtcOffset};
use uuid::Uuid;

/// How far ahead slots are planned.
pub(crate) const AHEAD: Duration = Duration::DAY;
/// A slot is due from so long before its time.
pub(crate) const LEAD: Duration = Duration::minutes(10);
/// How often the slots of a project are planned again.
pub(crate) const TURN: Duration = Duration::minutes(5);
/// The most samples a day the spread knows; a larger number counts as this one.
const MOST_A_DAY: i64 = 24;
const DAY_SECONDS: i64 = 86_400;

/// One prompt or variant on one engine, in the market of the prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pair {
    pub(crate) prompt: Uuid,
    pub(crate) engine: Uuid,
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) per_day: u32,
    /// The pair was never asked.
    pub(crate) new: bool,
    /// The time of its latest slot before now.
    pub(crate) last: Option<OffsetDateTime>,
}

/// A slot at or after the time of planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ahead {
    pub(crate) id: Uuid,
    pub(crate) prompt: Uuid,
    pub(crate) engine: Uuid,
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) due: OffsetDateTime,
    /// It waits for its time and nothing has started it.
    pub(crate) waiting: bool,
}

/// A slot to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wanted {
    pub(crate) prompt: Uuid,
    pub(crate) engine: Uuid,
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) due: OffsetDateTime,
    /// The first sample of a new pair, asked at once.
    pub(crate) first: bool,
}

/// What a turn of planning changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) add: Vec<Wanted>,
    /// Waiting slots that are no longer wanted.
    pub(crate) drop: Vec<Uuid>,
}

type Key<'a> = (Uuid, Uuid, &'a str, &'a str, OffsetDateTime);

/// A hash of the pair that stays the same on every server and in every release.
fn pair_hash(prompt: Uuid, engine: Uuid) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in prompt.as_bytes().iter().chain(engine.as_bytes()) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The time between two samples of a pair, in seconds.
fn cycle_seconds(per_day: u32) -> i64 {
    DAY_SECONDS / i64::from(per_day).clamp(1, MOST_A_DAY)
}

/// The cycle of a pair with this many samples a day.
pub(crate) fn cycle(per_day: u32) -> Duration {
    Duration::seconds(cycle_seconds(per_day))
}

/// How far after midnight UTC the first sample of the pair falls each day, in seconds.
pub(crate) fn offset(prompt: Uuid, engine: Uuid, per_day: u32) -> i64 {
    let cycle = cycle_seconds(per_day).unsigned_abs();
    i64::try_from(pair_hash(prompt, engine) % cycle).unwrap_or(0)
}

/// The times of the samples of a pair from `from` up to before `until`, the earliest first.
pub(crate) fn times(
    prompt: Uuid,
    engine: Uuid,
    per_day: u32,
    from: OffsetDateTime,
    until: OffsetDateTime,
) -> Vec<OffsetDateTime> {
    let samples = i64::from(per_day).clamp(1, MOST_A_DAY);
    let offset = offset(prompt, engine, per_day);
    let mut day = from.to_offset(UtcOffset::UTC).replace_time(Time::MIDNIGHT);
    let mut found = Vec::new();
    while day < until {
        for sample in 0..samples {
            let at = day + Duration::seconds(offset + sample * DAY_SECONDS / samples);
            if at >= from && at < until {
                found.push(at);
            }
        }
        day += Duration::DAY;
    }
    found
}

/// The wait after the first failed attempt of a slot; each next one waits twice as long, up to the longest.
const FIRST_RETRY: Duration = Duration::minutes(15);
const LONGEST_RETRY: Duration = Duration::hours(2);
/// The longest a slot may wait past its time before it is late.
const LONGEST_GRACE: Duration = Duration::hours(2);

/// When a slot is asked again after its attempt number `attempt` failed at `now`: 15 minutes later, then 30, 60 and 120.
/// None when that would pass the end of its cycle, where the next slot of the pair is due.
pub(crate) fn retry_at(
    attempt: i32,
    due: OffsetDateTime,
    per_day: u32,
    now: OffsetDateTime,
) -> Option<OffsetDateTime> {
    let doublings = attempt.clamp(1, 4) - 1;
    let wait = (FIRST_RETRY * 2_i32.pow(doublings.unsigned_abs())).min(LONGEST_RETRY);
    let at = now + wait;
    (at <= due + cycle(per_day)).then_some(at)
}

/// How long past its time a slot may still start: a quarter of its cycle, at most two hours.
pub(crate) fn grace(per_day: u32) -> Duration {
    (cycle(per_day) / 4_i32).min(LONGEST_GRACE)
}

/// When the next turn of planning begins: the next whole turn after `now`.
pub(crate) fn next_turn(now: OffsetDateTime) -> OffsetDateTime {
    let turn = TURN.whole_seconds();
    let at = now.unix_timestamp();
    let start = at - at.rem_euclid(turn) + turn;
    OffsetDateTime::from_unix_timestamp(start).unwrap_or(now + TURN)
}

/// The slots to add and to take back so every pair has its samples of the next 24 hours, and a new pair one at once.
pub(crate) fn plan(pairs: &[Pair], ahead: &[Ahead], now: OffsetDateTime) -> Plan {
    let mut wanted = Vec::new();
    for pair in pairs {
        let closest = cycle(pair.per_day) * 3 / 4;
        let mut from = now;
        if pair.new {
            wanted.push(slot(pair, now, true));
            from = now + closest;
        }
        if let Some(last) = pair.last {
            from = from.max(last + closest);
        }
        let regular = times(pair.prompt, pair.engine, pair.per_day, from, now + AHEAD);
        wanted.extend(regular.into_iter().map(|due| slot(pair, due, false)));
    }
    let planned: BTreeSet<Key> = ahead.iter().map(ahead_key).collect();
    let kept: BTreeSet<Key> = wanted.iter().map(wanted_key).collect();
    let drop = ahead
        .iter()
        .filter(|one| one.waiting && one.due >= now + LEAD)
        .filter(|one| !kept.contains(&ahead_key(one)))
        .map(|one| one.id)
        .collect();
    let add = wanted
        .iter()
        .filter(|one| !planned.contains(&wanted_key(one)))
        .cloned()
        .collect();
    Plan { add, drop }
}

fn slot(pair: &Pair, due: OffsetDateTime, first: bool) -> Wanted {
    Wanted {
        prompt: pair.prompt,
        engine: pair.engine,
        country: pair.country.clone(),
        language: pair.language.clone(),
        due,
        first,
    }
}

fn ahead_key(one: &Ahead) -> Key<'_> {
    (one.prompt, one.engine, &one.country, &one.language, one.due)
}

fn wanted_key(one: &Wanted) -> Key<'_> {
    (one.prompt, one.engine, &one.country, &one.language, one.due)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;
    use uuid::uuid;

    use super::*;

    const PROMPT: Uuid = uuid!("0193a1f0-0000-7000-8000-00000000a001");
    const ENGINE: Uuid = uuid!("0193a1f0-0000-7000-8000-00000000e001");
    const OTHER_ENGINE: Uuid = uuid!("0193a1f0-0000-7000-8000-00000000e002");
    const NOW: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);

    #[test]
    fn a_failed_slot_waits_15_30_60_and_120_minutes_within_its_cycle() {
        let waits: Vec<Option<OffsetDateTime>> = (1..=5)
            .map(|attempt| retry_at(attempt, NOW, 3, NOW))
            .collect();
        assert_eq!(
            waits,
            [
                Some(NOW + Duration::minutes(15)),
                Some(NOW + Duration::minutes(30)),
                Some(NOW + Duration::hours(1)),
                Some(NOW + Duration::hours(2)),
                Some(NOW + Duration::hours(2)),
            ]
        );
        let late = NOW + Duration::minutes(7 * 60 + 50);
        assert_eq!(retry_at(1, NOW, 3, late), None, "never past the next slot");
        assert_eq!(grace(3), Duration::hours(2));
        assert_eq!(grace(24), Duration::minutes(15));
    }

    fn pair(engine: Uuid, per_day: u32, new: bool) -> Pair {
        Pair {
            prompt: PROMPT,
            engine,
            country: "US".to_owned(),
            language: "en".to_owned(),
            per_day,
            new,
            last: None,
        }
    }

    fn gaps(times: &[OffsetDateTime]) -> Vec<Duration> {
        times.windows(2).map(|two| two[1] - two[0]).collect()
    }

    #[test]
    fn the_spread_of_a_pair_is_the_same_everywhere() {
        let golden = [(1, 66_797), (3, 9_197), (7, 5_615), (24, 1_997)];
        for (per_day, seconds) in golden {
            assert_eq!(offset(PROMPT, ENGINE, per_day), seconds, "{per_day} a day");
        }
        assert_eq!(
            offset(PROMPT, OTHER_ENGINE, 3),
            1_364,
            "another engine starts at its own time"
        );
        let day = times(PROMPT, ENGINE, 3, NOW, NOW + AHEAD);
        let expected = [
            datetime!(2026-03-02 10:33:17 UTC),
            datetime!(2026-03-02 18:33:17 UTC),
            datetime!(2026-03-03 02:33:17 UTC),
        ];
        assert_eq!(day, expected);
        let seven = times(PROMPT, ENGINE, 7, NOW, NOW + AHEAD);
        assert_eq!(seven.len(), 7);
        assert!(
            gaps(&seven)
                .iter()
                .all(|gap| (gap.whole_seconds() - 12_342).abs() <= 1),
            "seven a day lie a seventh of a day apart: {seven:?}"
        );
    }

    #[test]
    fn three_a_day_lie_at_least_six_hours_apart_over_days() {
        let week = times(PROMPT, ENGINE, 3, NOW, NOW + Duration::days(7));
        assert_eq!(week.len(), 21);
        assert!(
            gaps(&week).iter().all(|gap| *gap >= Duration::hours(6)),
            "{week:?}"
        );
        let new = plan(&[pair(ENGINE, 3, true)], &[], NOW);
        let dues: Vec<OffsetDateTime> = new.add.iter().map(|one| one.due).collect();
        assert_eq!(dues[0], NOW, "a new pair is asked at once");
        assert!(new.add[0].first && !new.add[1].first);
        assert!(
            gaps(&dues).iter().all(|gap| *gap >= Duration::hours(6)),
            "the first answer keeps the next sample away: {dues:?}"
        );
        let mut asked = pair(ENGINE, 3, false);
        asked.last = Some(NOW);
        let next = plan(&[asked], &[], NOW + TURN);
        let next: Vec<OffsetDateTime> = next.add.iter().map(|one| one.due).collect();
        assert_eq!(
            next,
            dues[1..],
            "the next turn keeps the first answer's distance"
        );
    }

    #[test]
    fn a_turn_adds_what_is_new_and_takes_back_what_is_not_wanted() {
        let first = plan(&[pair(ENGINE, 3, false)], &[], NOW);
        assert_eq!(
            first.add.len(),
            3,
            "an asked pair is not asked at once again"
        );
        assert_eq!(first.drop, Vec::<Uuid>::new(), "nothing to take back");
        let ahead: Vec<Ahead> = first
            .add
            .iter()
            .enumerate()
            .map(|(index, one)| Ahead {
                id: Uuid::from_u128(index as u128 + 1),
                prompt: one.prompt,
                engine: one.engine,
                country: one.country.clone(),
                language: one.language.clone(),
                due: one.due,
                waiting: true,
            })
            .collect();
        let later = NOW + TURN;
        let again = plan(&[pair(ENGINE, 3, false)], &ahead, later);
        assert_eq!(again, Plan::default(), "nothing changes within the day");

        let fewer = plan(&[pair(ENGINE, 1, false)], &ahead, later);
        assert!(
            fewer.add.is_empty(),
            "one a day falls on a time of three a day"
        );
        assert_eq!(fewer.drop.len(), 2, "the other two slots go");

        let off = plan(&[], &ahead, later);
        assert_eq!(
            off.drop.len(),
            3,
            "an engine that is off keeps no slot ahead"
        );
        let mut started = ahead.clone();
        started[0].waiting = false;
        let soon = Ahead {
            id: Uuid::from_u128(9),
            due: later + Duration::minutes(4),
            ..ahead[1].clone()
        };
        started.push(soon);
        let off = plan(&[], &started, later);
        assert_eq!(
            off.drop,
            vec![ahead[1].id, ahead[2].id],
            "a started slot and one about to start are left to their job"
        );

        let mut moved = pair(ENGINE, 3, false);
        moved.language = "de".to_owned();
        let moved = plan(&[moved], &ahead, later);
        assert_eq!(
            (moved.add.len(), moved.drop.len()),
            (3, 3),
            "a prompt in another language is another slot"
        );
    }

    #[test]
    fn the_next_turn_starts_at_a_whole_five_minutes() {
        assert_eq!(next_turn(NOW), datetime!(2026-03-02 09:05 UTC));
        assert_eq!(
            next_turn(datetime!(2026-03-02 09:07:31 UTC)),
            datetime!(2026-03-02 09:10 UTC)
        );
    }
}
