// SPDX-License-Identifier: Apache-2.0
//! What is put on the list, and what is taken back.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{CompanyDomain, WrittenAddress};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::owner::OwnerInPerson;
use crate::reason::{EntryReason, Level};
use crate::refusals::{say_why, wrong_entry};

ever_pinler_core::id_type!(
    /// One entry of the list.
    EntryId
);

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// How many people one call names at most.
pub const MAX_PEOPLE: usize = 500;

/// How many characters a note or an origin has at most.
pub const MAX_NOTE: usize = 500;

/// How many characters the key of an import has at most.
pub const MAX_KEY: usize = 200;

/// How many characters an owner writes at least when they take an entry back.
const LEAST_WHY: usize = 10;

/// Whom an entry is about.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EntryFor {
    /// A person this project knows.
    Contact(ContactId),
    /// Whoever reads this address.
    Address(WrittenAddress),
    /// Everybody at this domain and below it. Only `manual` can be about a company.
    Company(String),
}

/// The same once it is read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReadFor {
    /// A person this project knows.
    Contact(ContactId),
    /// Whoever reads this address.
    Address(Address),
    /// Everybody at this domain and below it.
    Company(CompanyDomain),
}

impl EntryFor {
    fn read(&self) -> Result<ReadFor, String> {
        match self {
            Self::Contact(id) => Ok(ReadFor::Contact(*id)),
            Self::Address(address) => {
                let address = address.read().map_err(|error| error.to_string())?;
                Ok(ReadFor::Address(address))
            }
            Self::Company(domain) => {
                let domain = CompanyDomain::read(domain).map_err(|error| error.to_string())?;
                Ok(ReadFor::Company(domain))
            }
        }
    }

    /// Refuses what no person can cause: a reason that does not go this far, or that is never about a company.
    fn fits(&self, reason: EntryReason, level: Level) -> Answer<()> {
        if !reason.goes_as_far_as(level) {
            let log = format!("{reason:?} is no reason for {level:?}");
            return Err(CallError::permanent("wrong_level", log));
        }
        if matches!(self, Self::Company(_)) && reason != EntryReason::Manual {
            let log = format!("{reason:?} is about a person and never about a company");
            return Err(CallError::permanent("wrong_level", log));
        }
        Ok(())
    }
}

/// Nobody is written to any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddEntry {
    /// The project it came to. For a workspace of separate clients a complaint and a "never again" hold for this one.
    pub project: ProjectId,
    /// Whom it is about.
    pub who: EntryFor,
    /// How far it goes.
    pub level: Level,
    /// Why.
    pub reason: EntryReason,
    /// When it happened, which may be before it is noted.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// The record that caused it: the mail that was marked as spam, the answer that says "never again".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub because: Option<RecordRef>,
    /// What somebody wrote beside it, at most [`MAX_NOTE`] characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Who notes it.
    pub actor: Actor,
}

impl AddEntry {
    /// Whom it is about, once everything else is right too. Whoever fills the contract asks this first.
    pub fn check(&self) -> Answer<Result<ReadFor, Problem>> {
        self.who.fits(self.reason, self.level)?;
        let mut wrong = Vec::new();
        let who = note_wrong(self.who.read(), "who", &mut wrong);
        let note = self.note.as_deref().unwrap_or_default();
        check_length(note, "note", &mut wrong);
        let who = who.filter(|_| wrong.is_empty());
        Ok(who.ok_or_else(|| wrong_entry(wrong)))
    }
}

/// What came of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddedEntry {
    /// Whether the list did not have it yet. The same level, reason and address is the same entry. What caused it a second
    /// time is noted beside the first.
    pub is_new: bool,
    /// The entry, when this project caused it. Nobody gets the id of an entry another project caused, because an id says
    /// when it was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryId>,
    /// How many messages waited for them and will not go.
    pub stopped: u64,
}

/// One line of a list from elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImportedEntry {
    /// Whom it is about.
    pub who: EntryFor,
    /// How far it goes.
    pub level: Level,
    /// Why.
    pub reason: EntryReason,
    /// The day it happened, when the list says so.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub on: Option<Date>,
    /// The word the list has for it, when it is none of ours. It stays as the note of the entry, at most [`MAX_NOTE`]
    /// characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Where a list comes from. Other kinds will follow, such as a service that is read by itself, so whoever reads an origin
/// says something sensible about one it does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ImportOrigin {
    /// A list somebody brings, named in their words, at most [`MAX_NOTE`] characters.
    List(String),
}

/// A list from elsewhere. One wrong line refuses all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImportEntries {
    /// The project it is for.
    pub project: ProjectId,
    /// What this piece of the import is called, at most [`MAX_KEY`] characters. The same key is the same piece, so it is
    /// noted once however often it is sent.
    pub key: String,
    /// Where the list comes from.
    pub origin: ImportOrigin,
    /// The lines, at most [`MAX_PEOPLE`].
    pub entries: Vec<ImportedEntry>,
    /// Who brings it.
    pub actor: Actor,
}

impl ImportEntries {
    /// Whom each line is about, in their order. Whoever fills the contract asks this first.
    pub fn check(&self) -> Answer<Result<Vec<ReadFor>, Problem>> {
        at_most_500(self.entries.len())?;
        if self.key.is_empty() || self.key.chars().count() > MAX_KEY {
            let log = format!("an import needs a key of 1 to {MAX_KEY} characters");
            return Err(CallError::permanent("wrong_key", log));
        }
        let mut wrong = Vec::new();
        let mut people = Vec::with_capacity(self.entries.len());
        for (place, line) in self.entries.iter().enumerate() {
            line.who.fits(line.reason, line.level)?;
            let path = format!("entries.{place}.who");
            people.extend(note_wrong(line.who.read(), &path, &mut wrong));
            let note = line.note.as_deref().unwrap_or_default();
            check_length(note, &format!("entries.{place}.note"), &mut wrong);
        }
        let ImportOrigin::List(words) = &self.origin;
        check_length(words, "origin", &mut wrong);
        if wrong.is_empty() {
            return Ok(Ok(people));
        }
        Ok(Err(wrong_entry(wrong)))
    }
}

/// What came of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImportedEntries {
    /// How many of them the list did not have yet.
    pub new: u64,
    /// How many messages waited for these people and will not go.
    pub stopped: u64,
}

/// Somebody may be written to again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LiftEntry {
    /// An owner takes an entry back.
    ByOwner {
        /// The entry.
        entry: EntryId,
        /// Why, in 10 to [`MAX_NOTE`] characters.
        why: String,
        /// The owner.
        owner: OwnerInPerson,
    },
    /// An answer was sorted as "never again" and was none. It takes back the entry this sorting made, and only that one. No
    /// owner is needed, but a person is.
    SortedWrongly {
        /// The project the answer came to.
        project: ProjectId,
        /// The answer, as [`AddEntry::because`] named it.
        message: RecordRef,
        /// Who corrects it. Whether they may answer there is asked by the module that sorts the answers.
        actor: Actor,
    },
}

/// Refuses a reason that is too short to say anything, or too long to be read.
pub fn check_why(why: &str) -> Result<(), Problem> {
    let length = why.trim().chars().count();
    if (LEAST_WHY..=MAX_NOTE).contains(&length) {
        return Ok(());
    }
    Err(say_why())
}

/// An entry that no longer holds.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub struct LiftedEntry {
    /// How far it went.
    pub level: Level,
    /// What it said.
    pub reason: EntryReason,
}

/// Somebody signed up again and confirmed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignedUpAgain {
    /// The person.
    pub contact: ContactId,
    /// The project of the audience.
    pub project: ProjectId,
    /// The audience they joined.
    pub audience: AudienceId,
    /// The event of the consent.
    pub consent: Uuid,
    /// When they confirmed. What they said after that stays.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// Refuses a call that names more than [`MAX_PEOPLE`]. It is a mistake of the caller, so no person reads it.
pub(crate) fn at_most_500(count: usize) -> Answer<()> {
    if count <= MAX_PEOPLE {
        return Ok(());
    }
    let log = format!("{count} people in one call, at most {MAX_PEOPLE} are answered");
    Err(CallError::permanent("too_many", log))
}

fn note_wrong(
    read: Result<ReadFor, String>,
    path: &str,
    wrong: &mut Vec<FieldProblem>,
) -> Option<ReadFor> {
    match read {
        Ok(who) => Some(who),
        Err(message) => {
            let path = path.to_owned();
            wrong.push(FieldProblem { path, message });
            None
        }
    }
}

fn check_length(text: &str, path: &str, wrong: &mut Vec<FieldProblem>) {
    if text.chars().count() > MAX_NOTE {
        wrong.push(FieldProblem {
            path: path.to_owned(),
            message: format!("must be at most {MAX_NOTE} characters"),
        });
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    fn about(who: EntryFor, level: Level, reason: EntryReason) -> AddEntry {
        AddEntry {
            project: ProjectId(Uuid::nil()),
            who,
            level,
            reason,
            at: datetime!(2026-03-02 09:00 UTC),
            because: None,
            note: None,
            actor: Actor::LocalOwner,
        }
    }

    fn company(domain: &str) -> EntryFor {
        EntryFor::Company(domain.to_owned())
    }

    #[test]
    fn an_entry_is_read_once_everything_in_it_is_right() {
        let ada = EntryFor::Address(WrittenAddress::from(" Ada@Example.com "));
        let entry = about(ada, Level::Workspace, EntryReason::Complaint);
        let ada = Address::parse("ada@example.com").expect("an address");
        assert_eq!(entry.check(), Ok(Ok(ReadFor::Address(ada))));

        let mut entry = about(company("no domain"), Level::Project, EntryReason::Manual);
        entry.note = Some("x".repeat(MAX_NOTE + 1));
        let refused = entry.check().expect("an answer").expect_err("a refusal");
        let read: Vec<(&str, &str)> = refused
            .errors
            .iter()
            .map(|one| (one.path.as_str(), one.message.as_str()))
            .collect();
        let expected = [
            ("who", "must be a domain"),
            ("note", "must be at most 500 characters"),
        ];
        assert_eq!(read, expected);
    }

    #[test]
    fn a_reason_that_does_not_go_this_far_is_a_mistake_of_the_caller() {
        let person = EntryFor::Contact(ContactId(Uuid::nil()));
        for entry in [
            about(person, Level::Project, EntryReason::Complaint),
            about(company("example.com"), Level::Workspace, EntryReason::Legal),
        ] {
            let error = entry.check().expect_err("a mistake");
            assert_eq!(error.code, "wrong_level");
        }
    }

    #[test]
    fn a_list_says_which_line_is_wrong() {
        let line = |who| ImportedEntry {
            who,
            level: Level::Workspace,
            reason: EntryReason::Manual,
            on: Some(date!(2025 - 12 - 03)),
            note: Some("Paused by hand".to_owned()),
        };
        let mut list = ImportEntries {
            project: ProjectId(Uuid::nil()),
            key: "old-list:1".to_owned(),
            origin: ImportOrigin::List("The list of the old shop".to_owned()),
            entries: vec![line(company("example.com")), line(company("example"))],
            actor: Actor::LocalOwner,
        };
        let refused = list.check().expect("an answer").expect_err("a refusal");
        assert_eq!(refused.errors[0].path, "entries.1.who");
        let written = serde_json::to_value(&list.entries[0]).expect("JSON");
        assert_eq!(written["on"], "2025-12-03");
        let origin = serde_json::to_value(&list.origin).expect("JSON");
        assert_eq!(origin["list"], "The list of the old shop");
        list.entries.truncate(1);
        list.entries[0].note = Some("x".repeat(MAX_NOTE + 1));
        let refused = list.check().expect("an answer").expect_err("a refusal");
        assert_eq!(refused.errors[0].path, "entries.0.note");
        list.entries[0].note = None;
        assert_eq!(list.check().expect("an answer").expect("people").len(), 1);
        list.key.clear();
        let error = list.check().expect_err("a mistake");
        assert_eq!(error.code, "wrong_key");
    }

    #[test]
    fn an_owner_says_why_in_words() {
        assert_eq!(check_why("  too short "), Err(say_why()));
        assert_eq!(check_why(&"x".repeat(MAX_NOTE + 1)), Err(say_why()));
        assert_eq!(check_why("Asked for it by phone."), Ok(()));
    }
}
