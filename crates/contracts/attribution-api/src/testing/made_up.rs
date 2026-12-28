// SPDX-License-Identifier: Apache-2.0
//! The made-up project of `fixtures/acme.json`, where each thing has a number that a person can follow by hand.

use std::ops::RangeInclusive;

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_inbox_api::GroupId;
use ever_pinler_people_api::SnapshotId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_site_data_api::figures::Money;
use ever_pinler_test_utils::CountedIds;
use serde::Deserialize;
use time::{Date, OffsetDateTime, UtcOffset};

use crate::figures::Verdict;
use crate::goal::{CountedBy, GoalId, GoalState, Health, ResultId};
use crate::measure::{Measure, NotMeasured};
use crate::told::WhyUnknown;
use crate::way::Way;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The project of the made-up data.
pub const PROJECT: ProjectId = ProjectId(CountedIds::nth(0x5000));

/// The id of a goal of the file.
#[must_use]
pub const fn goal_id(number: u32) -> GoalId {
    GoalId(CountedIds::nth(0x6000 + number as u64))
}

/// The id of a result of the file.
#[must_use]
pub const fn result_id(number: u32) -> ResultId {
    ResultId(CountedIds::nth(0x7000 + number as u64))
}

/// The id of a person of the file.
#[must_use]
pub const fn person(number: u32) -> ContactId {
    ContactId(CountedIds::nth(0x0010_0000 + number as u64))
}

/// The id of people of the file.
#[must_use]
pub const fn snapshot_id(number: u32) -> SnapshotId {
    SnapshotId(CountedIds::nth(0xA000 + number as u64))
}

/// The messages of a mail of the file.
#[must_use]
pub const fn group_id(number: u32) -> GroupId {
    GroupId(CountedIds::nth(0x9000 + number as u64))
}

/// A mail of the file as a record.
#[must_use]
pub const fn record(number: u32) -> RecordRef {
    mail_record(RecordKind::from_static("email"), 0x8000 + number as u64)
}

/// The version of the text of a mail as a record.
#[must_use]
pub const fn version(number: u32) -> RecordRef {
    mail_record(RecordKind::from_static("version"), 0x8800 + number as u64)
}

const fn mail_record(kind: RecordKind, number: u64) -> RecordRef {
    RecordRef::new(
        ModuleId::from_static("emails"),
        kind,
        CountedIds::nth(number),
    )
}

/// The amount of the file: whole units and the currency.
#[must_use]
pub fn amount((units, currency): &(i64, String)) -> Money {
    Money {
        micros: units * 1_000_000,
        currency: currency.clone(),
    }
}

/// People with numbers that follow each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct People {
    /// The number of the first one.
    pub first: u32,
    /// How many.
    pub count: u32,
}

impl People {
    /// Their numbers.
    #[must_use]
    pub const fn numbers(self) -> RangeInclusive<u32> {
        self.first..=self.first + self.count - 1
    }

    /// Whether this one is among them.
    #[must_use]
    pub fn has(self, person: u32) -> bool {
        self.numbers().contains(&person)
    }
}

/// A goal of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeGoal {
    /// Its number.
    pub id: u32,
    /// Its words.
    pub what: String,
    /// How many are wanted.
    #[serde(default)]
    pub how_many: Option<u64>,
    /// The last day.
    #[serde(default, with = "day::option")]
    pub by: Option<Date>,
    /// The first day.
    #[serde(with = "day")]
    pub since: Date,
    /// What makes a result.
    pub counted_by: CountedBy,
    /// Whether it is the goal of the project.
    pub is_project_goal: bool,
    /// Where it stands.
    pub state: GoalState,
    /// Whether the counting works.
    pub health: Health,
}

impl MadeGoal {
    /// Why nobody counts it, if so.
    #[must_use]
    pub const fn why_not(&self) -> Option<&NotMeasured> {
        match &self.health {
            Health::NotMeasured(why) => Some(why),
            _ => None,
        }
    }
}

/// A way of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeWay {
    /// Its id.
    pub way: Way,
    /// Its words.
    pub words: String,
    /// Whether somebody knows who got something of it.
    pub knows_who_got: bool,
    /// What there was.
    pub was: Vec<Measure>,
}

/// A mail of the file that went out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeSent {
    /// Its number as a record.
    pub record: u32,
    /// The number of its messages.
    pub group: u32,
    /// The number of its text.
    pub version: u32,
    /// When it arrived.
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    /// Who got it.
    pub people: People,
}

/// People of the file who were fixed at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeSnapshot {
    /// The number.
    pub id: u32,
    /// Who.
    pub people: People,
}

/// What can be said about two groups of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeVerdict {
    /// The number of those who got it.
    pub got: u32,
    /// The number of those who were left out.
    pub left_out: u32,
    /// What can be said.
    pub verdict: Verdict,
}

/// Whether a result counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// It counts.
    #[default]
    Counted,
    /// The same person did it again. The money counts, the number does not.
    Again,
    /// It was taken back.
    Back,
}

/// A result of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeResult {
    /// Its number.
    pub id: u32,
    /// The number of its goal.
    pub goal: u32,
    /// When it happened.
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    /// The number of the person.
    #[serde(default)]
    pub person: Option<u32>,
    /// Whether it counts.
    #[serde(default)]
    pub state: State,
    /// The way it was given to. Either this or `why`.
    #[serde(default)]
    pub way: Option<Way>,
    /// The mail that was followed.
    #[serde(default)]
    pub mail: Option<u32>,
    /// The campaign in the marks of the link.
    #[serde(default)]
    pub tag: Option<String>,
    /// Why nobody knows the way.
    #[serde(default)]
    pub why: Option<WhyUnknown>,
    /// Whole units and the currency.
    #[serde(default)]
    pub money: Option<(i64, String)>,
}

/// Results of people in a row, one for each, that differ in nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Many {
    first: u32,
    goal: u32,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    people: People,
}

/// The project of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeUp {
    #[serde(rename = "about")]
    _about: String,
    /// The day it is there.
    #[serde(with = "day")]
    pub today: Date,
    /// How many hours the clock of the project is ahead of UTC.
    pub hours_ahead: i8,
    /// The goals, its own first.
    pub goals: Vec<MadeGoal>,
    /// The ways.
    pub ways: Vec<MadeWay>,
    /// Why nobody counts visits.
    pub visits: NotMeasured,
    /// The mails.
    pub sent: Vec<MadeSent>,
    /// People who were fixed.
    pub snapshots: Vec<MadeSnapshot>,
    /// What can be said about two of them.
    pub verdicts: Vec<MadeVerdict>,
    /// The results.
    pub results: Vec<MadeResult>,
    #[serde(default)]
    many: Vec<Many>,
}

impl MadeUp {
    /// The project of `fixtures/acme.json`.
    #[must_use]
    pub fn acme() -> Self {
        let file = include_str!("../../fixtures/acme.json");
        let mut made: Self = serde_json::from_str(file).expect("the made-up project");
        for many in std::mem::take(&mut made.many) {
            let people = many.people.numbers().zip(many.first..);
            made.results.extend(people.map(|(person, id)| MadeResult {
                id,
                goal: many.goal,
                at: many.at,
                person: Some(person),
                state: State::Counted,
                way: None,
                mail: None,
                tag: None,
                why: Some(WhyUnknown::FollowedNothing),
                money: None,
            }));
        }
        made
    }

    /// The day of a moment, by the clock of the project.
    #[must_use]
    pub fn day_of(&self, at: OffsetDateTime) -> Date {
        let ahead = UtcOffset::from_hms(self.hours_ahead, 0, 0).expect("an offset");
        at.to_offset(ahead).date()
    }

    /// The people of a snapshot of the file.
    #[must_use]
    pub fn snapshot(&self, id: SnapshotId) -> Option<People> {
        let mut snapshots = self.snapshots.iter();
        let found = snapshots.find(|one| snapshot_id(one.id) == id);
        found.map(|one| one.people)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_result_has_a_way_or_a_reason() {
        let made = MadeUp::acme();
        assert_eq!(made.results.len(), 34 + 39);
        for result in &made.results {
            let id = result.id;
            assert_ne!(result.way.is_some(), result.why.is_some(), "result {id}");
            assert!(result.mail.is_none() || result.way.is_some(), "result {id}");
            assert!(made.goals.iter().any(|goal| goal.id == result.goal));
        }
        let mut ids: Vec<u32> = made.results.iter().map(|one| one.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), made.results.len(), "no number twice");
    }

    #[test]
    fn the_day_is_the_one_of_the_project() {
        let made = MadeUp::acme();
        let late = made.results.iter().find(|one| one.id == 13);
        let day = made.day_of(late.expect("result 13").at);
        assert_eq!(day.to_string(), "2026-02-24");
    }
}
