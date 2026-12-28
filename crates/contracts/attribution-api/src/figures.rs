// SPDX-License-Identifier: Apache-2.0
//! What came of single records, and of two groups of people.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_people_api::SnapshotId;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

pub use ever_pinler_inbox_api::AnswersAbout as About;

use crate::days::LONGEST_DAYS;
use crate::goal::{GoalId, ResultId};
use crate::measure::NotMeasured;
use crate::told::Sums;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// How many records one question names at most.
pub const MAX_ABOUT: usize = 50;

/// How many people one question names at most.
pub const MAX_ASKED: usize = 500;

/// The question what came of some records: of one e-mail, of the parts of a campaign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskRecords {
    /// The project.
    pub project: ProjectId,
    /// The goal, or nothing for the goal of the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalId>,
    /// The records, the messages that went out together, or the versions of a text, at most [`MAX_ABOUT`].
    pub about: Vec<About>,
    /// The people of the campaign. With them the answer says how many results of these people none of the records brought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<SnapshotId>,
    /// The mark `utm_campaign` in the links of the campaign. With it the answer says how many results came by such a link
    /// and belong to none of the records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// The last day that counts, in the time zone of the project. Without it, today.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub until: Option<Date>,
    /// Whether the results of each day are wanted too.
    #[serde(default)]
    pub by_day: bool,
}

/// How many people did it later without a sign that they followed the thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ComeAfter {
    /// So many. One person can stand in the number of several records, so these are never added up.
    People(u64),
    /// Nobody can know who saw it, such as an answer of an engine or an entry in a directory.
    NobodyCanKnow,
}

/// The results of one day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct DayFigure {
    /// The day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub day: Date,
    /// How many.
    pub results: u64,
}

/// What came of a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordFigures {
    /// Results that were given to it, because it was the thing the person followed.
    pub came_from: Sums,
    /// How many people the project knows brought these results. One person can bring several.
    pub people: u64,
    /// People who did it later without following it.
    pub came_after: ComeAfter,
    /// How many people got it, when that is known. It stands beside the results, so that 7 of 412 is no 7 of 9.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reached: Option<u64>,
    /// The first day that counts: the day the goal began, or the day the record went out.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub since: Date,
    /// The results of each day that has some, in the order of the days. Empty when nobody asked for them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<DayFigure>,
}

/// One record that was asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordTold {
    /// Which one.
    pub about: About,
    /// What came of it, or why nobody can say.
    pub told: RecordAnswer,
}

/// What came of a record, or why nobody can say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RecordAnswer {
    /// It was counted.
    Counted(RecordFigures),
    /// It was not.
    NotMeasured(NotMeasured),
}

/// What came of the records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordsTold {
    /// The goal.
    pub goal: GoalId,
    /// Each record that was asked about, in the order of the question.
    pub records: Vec<RecordTold>,
    /// Results that came by a link with the mark of the campaign and belong to none of the records. Only with a mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_tag: Option<Sums>,
    /// Results of the people of the campaign that nothing of it brought. Only with the people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_others: Option<Sums>,
}

/// The question whether something made a difference. It can only be answered for people who were divided by chance before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskGroups {
    /// The project.
    pub project: ProjectId,
    /// The goal, or nothing for the goal of the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalId>,
    /// The people who got it.
    pub got: SnapshotId,
    /// The people who were left out by chance.
    pub left_out: SnapshotId,
    /// The first day, in the time zone of the project.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub from: Date,
    /// The last day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub to: Date,
}

/// One group of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GroupFigures {
    /// How many people are in it.
    pub people: u32,
    /// How many of them reached the goal, each once.
    pub reached: u32,
}

/// What can be said about the difference between two groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// More people reached the goal because they got it. Chance alone makes such a difference in at most 5 of 100 cases.
    /// Only here may a page say "because of it".
    BecauseOfIt,
    /// Fewer people reached the goal because they got it.
    FewerBecauseOfIt,
    /// The difference is one that chance makes often.
    TooClose,
    /// There are too few people for an answer.
    TooFew {
        /// How many people each group would need to see a difference of this size.
        needed: u32,
    },
    /// The last day is not over.
    NotOver,
}

/// Two groups and what can be said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GroupsTold {
    /// The goal.
    pub goal: GoalId,
    /// Those who got it.
    pub got: GroupFigures,
    /// Those who were left out.
    pub left_out: GroupFigures,
    /// What can be said.
    pub verdict: Verdict,
}

/// The question who of these people reached a goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskReached {
    /// The project.
    pub project: ProjectId,
    /// The goal, or nothing for the goal of the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalId>,
    /// The people, at most [`MAX_ASKED`].
    pub contacts: Vec<ContactId>,
    /// Results at this moment or later.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub since: OffsetDateTime,
}

/// Somebody who reached the goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Reached {
    /// Who, by the id that was asked about.
    pub contact: ContactId,
    /// The first result since then.
    pub result: ResultId,
    /// When it happened.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

impl AskRecords {
    /// Refuses more than [`MAX_ABOUT`] records and one that stands there twice. Whoever implements the contract asks this
    /// first.
    pub fn check(&self) -> Answer<()> {
        let about: BTreeSet<_> = self.about.iter().collect();
        if about.len() < self.about.len() {
            let log = "a record stands in the question twice".to_owned();
            return Err(CallError::permanent("wrong_question", log));
        }
        check_count(self.about.len(), MAX_ABOUT, "records")
    }
}

impl AskReached {
    /// Refuses more than [`MAX_ASKED`] people.
    pub fn check(&self) -> Answer<()> {
        check_count(self.contacts.len(), MAX_ASKED, "people")
    }
}

impl AskGroups {
    /// Refuses a group that is compared with itself, and days that end before they begin.
    pub fn check(&self) -> Answer<()> {
        let days = (self.to - self.from).whole_days() + 1;
        if self.got != self.left_out && (1..=LONGEST_DAYS).contains(&days) {
            return Ok(());
        }
        let log = "one group is compared with itself, or over days that are none".to_owned();
        Err(CallError::permanent("wrong_question", log))
    }
}

impl GroupsTold {
    /// Whether the verdict fits the numbers. A page writes "because of it" from this and from nothing else.
    #[must_use]
    pub fn is_sound(&self) -> bool {
        let (got, left_out) = (self.got, self.left_out);
        if got.reached > got.people || left_out.reached > left_out.people {
            return false;
        }
        let share = |one: GroupFigures, other: GroupFigures| {
            u64::from(one.reached) * u64::from(other.people)
        };
        match self.verdict {
            Verdict::BecauseOfIt => share(got, left_out) > share(left_out, got),
            Verdict::FewerBecauseOfIt => share(got, left_out) < share(left_out, got),
            Verdict::TooFew { needed } => needed > got.people.min(left_out.people),
            Verdict::TooClose | Verdict::NotOver => true,
        }
    }
}

fn check_count(count: usize, most: usize, what: &str) -> Answer<()> {
    if (1..=most).contains(&count) {
        return Ok(());
    }
    let log = format!("{count} {what} in one question, and 1 to {most} are read");
    Err(CallError::permanent("wrong_question", log))
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};
    use uuid::Uuid;

    use super::*;

    const PROJECT: ProjectId = ProjectId(Uuid::from_u128(1));

    fn group(id: u128) -> About {
        About::Group(ever_pinler_inbox_api::GroupId(Uuid::from_u128(id)))
    }

    fn records(about: Vec<About>) -> AskRecords {
        AskRecords {
            project: PROJECT,
            goal: None,
            about,
            people: None,
            tag: None,
            until: None,
            by_day: false,
        }
    }

    #[test]
    fn a_question_that_is_too_long_is_a_mistake_of_the_caller() {
        assert_eq!(records(vec![group(1), group(2)]).check(), Ok(()));
        for wrong in [
            vec![],
            vec![group(1), group(1)],
            (0..51).map(group).collect(),
        ] {
            let refused = records(wrong).check().expect_err("refused");
            assert_eq!(&*refused.code, "wrong_question");
        }
        let reached = |count: u128| AskReached {
            project: PROJECT,
            goal: None,
            contacts: (0..count)
                .map(|id| ContactId(Uuid::from_u128(id)))
                .collect(),
            since: datetime!(2026-03-02 09:00 UTC),
        };
        assert_eq!(reached(500).check(), Ok(()));
        assert!(reached(0).check().is_err() && reached(501).check().is_err());
        let groups = |got: u128, left_out: u128, to: Date| AskGroups {
            project: PROJECT,
            goal: None,
            got: SnapshotId(Uuid::from_u128(got)),
            left_out: SnapshotId(Uuid::from_u128(left_out)),
            from: date!(2026 - 03 - 01),
            to,
        };
        assert_eq!(groups(1, 2, date!(2026 - 03 - 28)).check(), Ok(()));
        assert!(groups(1, 1, date!(2026 - 03 - 28)).check().is_err());
        assert!(groups(1, 2, date!(2026 - 02 - 28)).check().is_err());
    }

    #[test]
    fn because_of_it_needs_more_people_who_did_it() {
        let told = |got: (u32, u32), left_out: (u32, u32), verdict| {
            let group = |(people, reached)| GroupFigures { people, reached };
            GroupsTold {
                goal: GoalId(Uuid::from_u128(7)),
                got: group(got),
                left_out: group(left_out),
                verdict,
            }
        };
        let table = [
            (told((200, 12), (200, 3), Verdict::BecauseOfIt), true),
            (told((200, 3), (200, 12), Verdict::BecauseOfIt), false),
            (told((200, 3), (200, 12), Verdict::FewerBecauseOfIt), true),
            (told((200, 12), (200, 8), Verdict::TooClose), true),
            (
                told((20, 3), (20, 1), Verdict::TooFew { needed: 160 }),
                true,
            ),
            (
                told((200, 3), (200, 1), Verdict::TooFew { needed: 160 }),
                false,
            ),
            (told((20, 21), (20, 1), Verdict::NotOver), false),
        ];
        for (told, sound) in table {
            assert_eq!(told.is_sound(), sound, "{told:?}");
        }
    }
}
