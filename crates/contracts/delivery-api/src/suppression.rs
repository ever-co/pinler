// SPDX-License-Identifier: Apache-2.0
//! The service `delivery.suppression@1`: "do not write".

use std::collections::BTreeMap;

use ever_pinler_core::contract;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_people_api::WrittenAddress;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::entry::{
    AddEntry, AddedEntry, EntryId, ImportEntries, ImportedEntries, LiftEntry, LiftedEntry,
    SignedUpAgain,
};
use crate::reason::{BlockReason, COMPANY_SENTENCE, Level};

/// Somebody who may be written to or not.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Addressee {
    /// A person this project knows.
    Contact(ContactId),
    /// Whoever reads this address.
    Address(WrittenAddress),
}

/// People somebody would like to write to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskBlocks {
    /// The project that writes.
    pub project: ProjectId,
    /// The audience it writes to. Without one nobody asks who left an audience.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<AudienceId>,
    /// The people, at most [`MAX_PEOPLE`](crate::MAX_PEOPLE).
    pub people: Vec<Addressee>,
}

/// One of them, asked in the transaction of the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskBlocksHere {
    /// The project that writes.
    pub project: ProjectId,
    /// The audience it writes to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<AudienceId>,
    /// The person.
    pub who: Addressee,
}

/// Asks whether the projects of a workspace are separate clients, as those of an agency are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskClients {
    /// The project somebody acts for.
    pub project: ProjectId,
}

/// Whether the projects of a workspace are separate clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Clients {
    /// While they are, a complaint and a "never again" hold for the project they came to, and no project is told what
    /// another one has. Also true for a project this workspace does not have, because nobody is told anything about it.
    pub separate: bool,
}

/// One "no".
///
/// Most stand on the list. Three do not and are found while it is asked: `example`, `no-address`, which is also the answer
/// for a person this project does not know, and `shared-address`. They stand on the level of the project and have no entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Block {
    /// How far it goes.
    pub level: Level,
    /// Why.
    pub reason: BlockReason,
    /// Whether it is about their whole company.
    pub company: bool,
    /// Whether the project that asks caused it. Of an entry another project caused, nothing more than level and reason is
    /// said: a date or a record would tell that the other project knows this person.
    pub here: bool,
    /// The entry, when it is one of this project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryId>,
    /// When it happened, when this project caused it and knows the day.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub since: Option<OffsetDateTime>,
    /// The record that caused it in this project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub because: Option<RecordRef>,
}

impl Block {
    /// One that another project caused, or that stands on no list.
    #[must_use]
    pub const fn plain(level: Level, reason: BlockReason) -> Self {
        Self {
            level,
            reason,
            company: false,
            here: false,
            entry: None,
            since: None,
            because: None,
        }
    }

    /// What a person reads.
    #[must_use]
    pub const fn sentence(&self) -> &'static str {
        if self.company {
            return COMPANY_SENTENCE;
        }
        self.reason.sentence()
    }
}

/// Whether somebody may be written to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Standing {
    /// The person, as they were asked for.
    pub who: Addressee,
    /// Everything that speaks against it, the furthest level first. Nothing for somebody who is free.
    pub blocks: Vec<Block>,
}

impl Standing {
    /// Puts together what was found: each reason once on each level, in one order. Of two entries that say the same, the one
    /// of this project is kept, and of two of this project the older one.
    #[must_use]
    pub fn of(who: Addressee, found: Vec<Block>) -> Self {
        let mut kept: BTreeMap<(Level, BlockReason, bool), Block> = BTreeMap::new();
        for block in found {
            let place = (block.level, block.reason, block.company);
            let is_better = kept
                .get(&place)
                .is_none_or(|other| rank(&block) < rank(other));
            if is_better {
                kept.insert(place, block);
            }
        }
        let blocks = kept.into_values().collect();
        Self { who, blocks }
    }

    /// Whether nothing speaks against it.
    #[must_use]
    pub const fn is_free(&self) -> bool {
        self.blocks.is_empty()
    }
}

/// The lower one says more: first those of this project, and among them the older ones with a known day.
fn rank(block: &Block) -> (bool, bool, Option<OffsetDateTime>, Option<EntryId>) {
    (!block.here, block.since.is_none(), block.since, block.entry)
}

contract! {
    /// Whom nobody writes to. One question asks every level.
    pub trait DeliverySuppression = "delivery.suppression" @ 1, Service {
        /// For each of these people, in their order, everything that speaks against writing to them. An address blocks
        /// whoever reads it, and a person is asked with every id they have in this project. Only `hard-bounce` holds for its
        /// address alone.
        fn ask(AskBlocks) -> Vec<Standing> as "ask", resend Safe;
        /// The same for one person, in the transaction of a sign-up that is not saved yet.
        fn ask_here(in transaction, AskBlocksHere) -> Standing as "ask-here", resend Safe;
        /// Puts somebody or a company on the list, and stops what waits for them in the same transaction.
        fn add(in transaction, AddEntry) -> Result<AddedEntry, Problem> as "add", resend Safe;
        /// Takes over a piece of a list from elsewhere, once for each key, and stops what waits for these people. A key that
        /// was used for other lines is a mistake of the caller, `key_in_use`.
        fn import(in transaction, ImportEntries) -> Result<ImportedEntries, Problem> as "import", resend Safe;
        /// Takes back one entry and answers it. Nothing when it held no more, or when something else caused it too and it
        /// stays.
        fn lift(in transaction, LiftEntry) -> Result<Option<LiftedEntry>, Problem> as "lift", resend Safe;
        /// Takes back what only the person can: that they left this audience, wanted nothing more from this product, or never
        /// again. `subscribers` calls it after a confirmation, and nobody else. What they said after it stays, and so does
        /// everything an owner or nobody lifts. Answers what was lifted.
        fn signed_up_again(in transaction, SignedUpAgain) -> Result<Vec<LiftedEntry>, Problem> as "signed-up-again", resend Safe;
        /// Whether the projects of this workspace are separate clients, as it is while the caller changes something. A module
        /// that shows one project what another one has asks this first.
        fn clients(in transaction, AskClients) -> Clients as "clients", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use time::Duration;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    const EARLY: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);

    fn here(since: Option<OffsetDateTime>) -> Block {
        Block {
            here: true,
            entry: Some(EntryId(Uuid::nil())),
            since,
            ..Block::plain(Level::Workspace, BlockReason::Complaint)
        }
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn DeliverySuppression as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("ask", Resend::Safe, false),
            ("ask-here", Resend::Safe, true),
            ("add", Resend::Safe, true),
            ("import", Resend::Safe, true),
            ("lift", Resend::Safe, true),
            ("signed-up-again", Resend::Safe, true),
            ("clients", Resend::Safe, true),
        ];
        assert_eq!(marks, expected);
        let name = <dyn DeliverySuppression as Contract>::CONTRACT.to_string();
        assert_eq!(name, "delivery.suppression@1");
    }

    #[test]
    fn each_reason_is_said_once_with_what_this_project_knows() {
        let who = || Addressee::Contact(ContactId(Uuid::nil()));
        let elsewhere = Block::plain(Level::Workspace, BlockReason::Complaint);
        let left = Block::plain(Level::Project, BlockReason::NotThisProduct);
        let later = here(Some(EARLY + Duration::DAY));
        let found = vec![
            left.clone(),
            elsewhere,
            here(None),
            later,
            here(Some(EARLY)),
        ];
        let standing = Standing::of(who(), found);
        assert_eq!(standing.blocks, [here(Some(EARLY)), left]);
        assert!(!standing.is_free());
        assert!(Standing::of(who(), Vec::new()).is_free());
    }

    #[test]
    fn a_company_has_a_sentence_of_its_own() {
        let person = Block::plain(Level::Project, BlockReason::Manual);
        assert_eq!(person.sentence(), BlockReason::Manual.sentence());
        let company = Block {
            company: true,
            ..person
        };
        assert_eq!(company.sentence(), COMPANY_SENTENCE);
    }
}
