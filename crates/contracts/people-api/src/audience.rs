// SPDX-License-Identifier: Apache-2.0
//! The service `people.audience@1`: which people of a project belong together.

use ever_pinler_approvals_api::Fingerprint;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

use crate::contacts::{MAX_PEOPLE, check_count};
use crate::rule::Rule;

/// How many people one page holds at most.
pub const MAX_GROUP_PAGE: usize = 200;

/// How many people one snapshot holds at most.
pub const MAX_IN_SNAPSHOT: u32 = 100_000;

/// The longest key of a snapshot, in characters.
pub const SNAPSHOT_KEY_LENGTH: usize = 200;

/// How long a snapshot is there at least.
pub const SNAPSHOT_STAYS: Duration = Duration::days(90);

/// How far ahead [`Audience::keep`] reaches at most, a little over three years.
pub const LONGEST_KEPT: Duration = Duration::days(1_100);

ever_pinler_core::id_type!(
    /// A rule somebody saved under a name.
    SegmentId
);
ever_pinler_core::id_type!(
    /// The people of a rule at one moment.
    SnapshotId
);

/// People who are asked for each time anew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Group {
    /// Whoever fits this rule now.
    Rule(Rule),
    /// Whoever fits the rule of this segment now.
    Segment(SegmentId),
}

/// People to go through page by page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GroupToRead {
    /// Whoever fits this rule now.
    Rule(Rule),
    /// Whoever fits the rule of this segment now.
    Segment(SegmentId),
    /// The people of this snapshot, who stay the same.
    Snapshot(SnapshotId),
}

/// A rule to look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckRule {
    /// The project. Its own fields and tags count.
    pub project: ProjectId,
    /// The rule.
    pub rule: Rule,
}

/// A rule in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleInWords {
    /// The sentence, made from the rule and never by a model.
    pub sentence: String,
    /// The fields it asks, each once, by name.
    pub fields: Vec<DeclName>,
}

/// The question how many people belong to a group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CountGroup {
    /// The project.
    pub project: ProjectId,
    /// Who.
    pub group: Group,
}

/// How many people belong to a group. Made-up people, who show a first project how people look, do not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GroupCount {
    /// All of them.
    pub people: u32,
    /// Those whose address is known.
    pub with_address: u32,
}

/// The question who belongs to a group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PageOfGroup {
    /// The project.
    pub project: ProjectId,
    /// Who.
    pub group: GroupToRead,
    /// The last person of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<ContactId>,
    /// How many, at most [`MAX_GROUP_PAGE`].
    pub limit: u32,
}

/// The question who of some people belong to a group now, for whoever has people in hand and asks about them together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WhoFits {
    /// The project.
    pub project: ProjectId,
    /// The group.
    pub group: Group,
    /// The people, at most [`MAX_PEOPLE`].
    pub contacts: Vec<ContactId>,
}

/// The question why somebody fits a rule or does not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExplainRule {
    /// The project.
    pub project: ProjectId,
    /// The rule.
    pub rule: Rule,
    /// The person.
    pub contact: ContactId,
}

/// Whether somebody fits a rule, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Explained {
    /// Whether they fit.
    pub fits: bool,
    /// Each condition of the rule, from the first to the last.
    pub conditions: Vec<ExplainedCondition>,
}

/// Whether one condition holds for somebody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExplainedCondition {
    /// Where it stands in the rule, as [`Rule::conditions`] names it.
    pub place: String,
    /// What it says, in words.
    pub words: String,
    /// Whether it holds.
    pub holds: bool,
}

/// The wish to fix who belongs to a group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TakeSnapshot {
    /// What it is called, at most [`SNAPSHOT_KEY_LENGTH`] characters. The same key is the same snapshot.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// Who.
    pub group: Group,
    /// Who asks.
    pub actor: Actor,
}

/// The wish to have a snapshot without some of its people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NarrowSnapshot {
    /// What the new one is called, at most [`SNAPSHOT_KEY_LENGTH`] characters. All calls with one key make one snapshot.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The one to start from, the same in all calls. It stays as it is.
    pub snapshot: SnapshotId,
    /// Who is not in the new one, at most [`MAX_PEOPLE`] in one call.
    pub without: Vec<ContactId>,
    /// Whether this is the last call. From then on the new one stays the same.
    pub is_last: bool,
    /// Who asks.
    pub actor: Actor,
}

/// The wish that a snapshot stays longer, because something still works with it: a campaign that runs, or a yes that names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeepSnapshot {
    /// The project.
    pub project: ProjectId,
    /// The snapshot.
    pub snapshot: SnapshotId,
    /// Until when. A time further ahead than [`LONGEST_KEPT`] counts as that.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub until: OffsetDateTime,
    /// Who asks.
    pub actor: Actor,
}

/// People who were fixed at one moment, and nobody made up among them. Only somebody who is erased or removed is taken out
/// later: who no longer fits the rule stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Snapshot {
    /// Its id.
    pub id: SnapshotId,
    /// How many people it holds.
    pub count: u32,
    /// The mark of the rule it was made with.
    pub mark: Fingerprint,
    /// When.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// Until when it is there at least: [`SNAPSHOT_STAYS`] from the moment it was made, and longer once somebody said
    /// [`keep`](Audience::keep). Later it may be gone.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub kept_until: OffsetDateTime,
}

impl Group {
    /// Refuses a rule that breaks a limit. Whoever implements [`Audience`] asks this first.
    pub fn check(&self) -> Result<(), Problem> {
        match self {
            Self::Rule(rule) => rule.check(),
            Self::Segment(_) => Ok(()),
        }
    }
}

impl From<Group> for GroupToRead {
    fn from(group: Group) -> Self {
        match group {
            Group::Rule(rule) => Self::Rule(rule),
            Group::Segment(segment) => Self::Segment(segment),
        }
    }
}

impl PageOfGroup {
    /// Refuses a page of none or of more than [`MAX_GROUP_PAGE`], and a rule that breaks a limit. Whoever implements
    /// [`Audience`] asks this first.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        let limit = usize::try_from(self.limit).unwrap_or(usize::MAX);
        if !(1..=MAX_GROUP_PAGE).contains(&limit) {
            let log = format!("a page of {limit} people, and 1 to {MAX_GROUP_PAGE} are given");
            return Err(CallError::permanent("wrong_limit", log));
        }
        Ok(match &self.group {
            GroupToRead::Rule(rule) => rule.check(),
            GroupToRead::Segment(_) | GroupToRead::Snapshot(_) => Ok(()),
        })
    }
}

impl WhoFits {
    /// Refuses more than [`MAX_PEOPLE`] people, and a rule that breaks a limit. Whoever implements [`Audience`] asks this
    /// first.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        check_count(&self.contacts, MAX_PEOPLE)?;
        Ok(self.group.check())
    }
}

impl TakeSnapshot {
    /// Refuses a wrong key, and a rule that breaks a limit. Whoever implements [`Audience`] asks this first.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        check_key(&self.key)?;
        Ok(self.group.check())
    }
}

impl NarrowSnapshot {
    /// Refuses a wrong key and more than [`MAX_PEOPLE`] people. Whoever implements [`Audience`] asks this first.
    pub fn check(&self) -> Answer<()> {
        check_key(&self.key)?;
        check_count(&self.without, MAX_PEOPLE)
    }
}

impl KeepSnapshot {
    /// Until when the snapshot stays now. It is never shorter than what was said before. Whoever implements [`Audience`]
    /// writes this.
    #[must_use]
    pub fn kept_until(&self, now: OffsetDateTime, before: OffsetDateTime) -> OffsetDateTime {
        self.until.min(now + LONGEST_KEPT).max(before)
    }
}

fn check_key(key: &str) -> Answer<()> {
    if (1..=SNAPSHOT_KEY_LENGTH).contains(&key.chars().count()) {
        return Ok(());
    }
    let log = format!("a snapshot needs a key of 1 to {SNAPSHOT_KEY_LENGTH} characters");
    Err(CallError::permanent("wrong_key", log))
}

contract! {
    /// Which people of a project belong together.
    pub trait Audience = "people.audience" @ 1, Service {
        /// Says a rule in words, or what is wrong with it.
        fn check(CheckRule) -> Result<RuleInWords, Problem> as "check", resend Safe;
        /// How many people belong to a group. When it takes too long this fails and is asked again. It never says 0 then.
        fn count(CountGroup) -> Result<GroupCount, Problem> as "count", resend Safe;
        /// The people of a group, by their id. Nobody comes twice, also when the group changes between two pages. Made-up
        /// people are among them, except in a snapshot, so whoever writes to a group goes by its snapshot.
        fn page(PageOfGroup) -> Result<Vec<ContactId>, Problem> as "page", resend Safe;
        /// Who of these people belong to a group now, in the order they were named. Made-up people never do here, as in a
        /// snapshot, and neither does an id that went in a merge.
        fn who_fits(WhoFits) -> Result<Vec<ContactId>, Problem> as "who-fits", resend Safe;
        /// Whether somebody fits a rule, with the answer of each condition. Nobody fits whom the project does not know.
        fn explain(ExplainRule) -> Result<Explained, Problem> as "explain", resend Safe;
        /// Fixes who belongs to a group now, once for each key: the same key gives the same snapshot, without those who were
        /// erased since. A key that was used for another group is a mistake of the caller, `key_in_use`.
        fn snapshot(in transaction, TakeSnapshot) -> Result<Snapshot, Problem> as "snapshot", resend Safe;
        /// Makes a new snapshot without some people, in one call or in several with one key. After the last call it stays the
        /// same: a call that would still take somebody out is a mistake of the caller, `snapshot_done`. Until then nobody
        /// gets its pages.
        fn narrow(in transaction, NarrowSnapshot) -> Result<Snapshot, Problem> as "narrow", resend Safe;
        /// Keeps a snapshot longer than the days each one has, in the transaction of the yes that names it. The longest wish
        /// counts, and nobody has to take one back. Who is erased or removed is taken out of it all the same.
        fn keep(in transaction, KeepSnapshot) -> Result<Snapshot, Problem> as "keep", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use uuid::Uuid;

    use super::*;

    const BOATS: ProjectId = ProjectId(Uuid::from_u128(1));

    fn no_rule() -> Rule {
        Rule::All(Vec::new())
    }

    fn segment() -> SegmentId {
        SegmentId(Uuid::from_u128(2))
    }

    fn code<T>(answer: Answer<T>) -> Option<String> {
        answer.err().map(|error| error.code.into_owned())
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn Audience as Contract>::operations();
        let marks: Vec<(&str, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.in_transaction))
            .collect();
        let expected = [
            ("check", false),
            ("count", false),
            ("page", false),
            ("who-fits", false),
            ("explain", false),
            ("snapshot", true),
            ("narrow", true),
            ("keep", true),
        ];
        assert_eq!(marks, expected);
        assert!(operations.iter().all(|one| one.resend == Resend::Safe));
        let name = <dyn Audience as Contract>::CONTRACT.to_string();
        assert_eq!(name, "people.audience@1");
    }

    #[test]
    fn a_page_has_a_size_and_a_rule_that_holds() {
        let page = |group: GroupToRead, limit: u32| PageOfGroup {
            project: BOATS,
            group,
            after: None,
            limit,
        };
        let of_segment = |limit: u32| page(GroupToRead::Segment(segment()), limit);
        for limit in [1, 200] {
            assert_eq!(of_segment(limit).check(), Ok(Ok(())));
        }
        for limit in [0, 201] {
            let refused = code(of_segment(limit).check());
            assert_eq!(refused.as_deref(), Some("wrong_limit"));
        }
        let refused = page(Group::Rule(no_rule()).into(), 1).check();
        let refused = refused.expect("an answer").expect_err("a refusal");
        assert_eq!(refused.errors[0].path, "rule.all");
    }

    #[test]
    fn a_snapshot_has_a_key_and_a_rule_that_holds() {
        let take = |key: String, group: Group| TakeSnapshot {
            key,
            project: BOATS,
            group,
            actor: Actor::LocalOwner,
        };
        let longest = "é".repeat(SNAPSHOT_KEY_LENGTH);
        let of_segment = |key: &str| take(key.to_owned(), Group::Segment(segment()));
        assert_eq!(of_segment(&longest).check(), Ok(Ok(())));
        for key in [String::new(), format!("{longest}é")] {
            let refused = code(of_segment(&key).check());
            assert_eq!(refused.as_deref(), Some("wrong_key"));
        }
        let empty = take("round-1".to_owned(), Group::Rule(no_rule()));
        assert!(empty.check().expect("an answer").is_err());
    }

    #[test]
    fn the_longest_wish_to_keep_a_snapshot_counts() {
        let now = time::macros::datetime!(2026-03-02 09:00 UTC);
        let days = |days: i64| now + Duration::days(days);
        let wish = |until: OffsetDateTime| KeepSnapshot {
            project: BOATS,
            snapshot: SnapshotId(Uuid::from_u128(3)),
            until,
            actor: Actor::LocalOwner,
        };
        assert_eq!(wish(days(400)).kept_until(now, days(90)), days(400));
        assert_eq!(wish(days(10)).kept_until(now, days(90)), days(90));
        let far = wish(days(9_000)).kept_until(now, days(90));
        assert_eq!(far, now + LONGEST_KEPT);
    }

    #[test]
    fn one_call_names_at_most_500_people() {
        let narrow = |key: &str, people: usize| NarrowSnapshot {
            key: key.to_owned(),
            project: BOATS,
            snapshot: SnapshotId(Uuid::from_u128(3)),
            without: vec![ContactId(Uuid::from_u128(4)); people],
            is_last: true,
            actor: Actor::LocalOwner,
        };
        assert_eq!(narrow("round-1", MAX_PEOPLE).check(), Ok(()));
        let too_many = code(narrow("round-1", MAX_PEOPLE + 1).check());
        assert_eq!(too_many.as_deref(), Some("too_many"));
        assert_eq!(code(narrow("", 1).check()).as_deref(), Some("wrong_key"));

        let who_fits = |group: Group, people: usize| WhoFits {
            project: BOATS,
            group,
            contacts: vec![ContactId(Uuid::from_u128(4)); people],
        };
        let of_segment = |people: usize| who_fits(Group::Segment(segment()), people).check();
        assert_eq!(of_segment(MAX_PEOPLE), Ok(Ok(())));
        let too_many = code(of_segment(MAX_PEOPLE + 1));
        assert_eq!(too_many.as_deref(), Some("too_many"));
        let refused = who_fits(Group::Rule(no_rule()), 1).check();
        assert!(refused.expect("an answer").is_err(), "a rule that holds");
    }
}
