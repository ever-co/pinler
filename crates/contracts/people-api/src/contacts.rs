// SPDX-License-Identifier: Apache-2.0
//! The service `people.contacts@1` and what its methods take.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::address_rules::{may_keep, may_keep_texts};
use crate::check::{SOURCE_NEEDED, Wrong};
use crate::contact::{Contact, FoundPerson, ReadContact, ToSend};
use crate::known_by::{AskKnownBy, KnownBy};
use crate::outreach::OutreachProof;
use crate::profile::Profile;
use crate::source::Source;
use crate::whom::{Known, Whom, WrittenAddress};

/// How many people one question for the whole of them may name.
pub const MAX_IDS: usize = 100;

/// How many people one change of tags, or one question before a send, may name.
pub const MAX_PEOPLE: usize = 500;

/// How many tags a person has in a project.
pub const MAX_TAGS: usize = 50;

/// The longest tag, in characters.
pub const TAG_LENGTH: usize = 60;

/// What happens to a detail that is known already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FillRule {
    /// It stays. Only what is empty is filled.
    EmptyOnly,
    /// The new one takes its place.
    Overwrite,
}

/// A person who is wanted in a project, known there or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FindOrCreate {
    /// The project.
    pub project: ProjectId,
    /// Who.
    pub whom: Whom,
    /// What is known about them. An empty text says nothing here.
    pub profile: Profile,
    /// Where they come from.
    pub source: Source,
    /// What happens to details the project has already.
    pub fill: FillRule,
    /// Who asks.
    pub actor: Actor,
}

/// The same after the check, in the form that is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenPerson {
    /// Who.
    pub whom: Known,
    /// What is known about them, without empty texts.
    pub profile: Profile,
    /// Where they come from.
    pub source: Source,
}

impl FindOrCreate {
    /// Says everything that is wrong, or that the address is not kept. Whoever implements [`Contacts`] asks this first.
    pub fn check(&self) -> Result<GivenPerson, Problem> {
        let mut wrong = Wrong::default();
        let whom = self.whom.check(&mut wrong);
        let mut profile = self.profile.check(&mut wrong);
        let source = self.source.check(&mut wrong);
        let Some(whom) = whom else {
            return wrong.or(()).and_then(|()| Err(Problem::internal()));
        };
        wrong.or(())?;
        profile.drop_empty();
        if let Known::Address(address) = &whom {
            may_keep(address, &source)?;
        }
        may_keep_texts(profile.texts(), &source)?;
        Ok(GivenPerson {
            whom,
            profile,
            source,
        })
    }
}

/// Whom to look for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LookFor {
    /// The person with this address. A text that is none belongs to nobody.
    Address(WrittenAddress),
    /// The person with this login at this host.
    Login {
        /// The host, such as `github.com`.
        host: String,
        /// The name they have there.
        login: String,
    },
}

/// The question whether a project knows somebody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FindContact {
    /// The project.
    pub project: ProjectId,
    /// Whom.
    pub whom: LookFor,
}

/// One person of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OneContact {
    /// The project.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
}

pub(crate) fn check_count<T>(people: &[T], most: usize) -> Answer<()> {
    if people.len() <= most {
        return Ok(());
    }
    let log = format!("{} people, and at most {most} are taken", people.len());
    Err(CallError::permanent("too_many", log))
}

/// Up to [`MAX_IDS`] people to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadContacts {
    /// The project.
    pub project: ProjectId,
    /// The people.
    pub contacts: Vec<ContactId>,
}

impl ReadContacts {
    /// Refuses more than [`MAX_IDS`]. Whoever implements [`Contacts`] asks this first.
    pub fn check(&self) -> Answer<()> {
        check_count(&self.contacts, MAX_IDS)
    }
}

/// Up to [`MAX_PEOPLE`] people something is sent to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskContacts {
    /// The project.
    pub project: ProjectId,
    /// The people.
    pub contacts: Vec<ContactId>,
}

impl AskContacts {
    /// Refuses more than [`MAX_PEOPLE`]. Whoever implements [`Contacts`] asks this first.
    pub fn check(&self) -> Answer<()> {
        check_count(&self.contacts, MAX_PEOPLE)
    }
}

/// Changes to one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateContact {
    /// The project.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
    /// The details that change. An empty text clears one.
    pub changes: Profile,
    /// Their address, when it is a new one. The person keeps their id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<WrittenAddress>,
    /// Where this comes from. A new address needs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// Who asks.
    pub actor: Actor,
}

/// The same after the check, in the form that is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenChanges {
    /// The details that change. An empty text clears one.
    pub changes: Profile,
    /// The new address, with where it comes from.
    pub address: Option<(Address, Source)>,
    /// Where the details come from.
    pub source: Option<Source>,
}

impl UpdateContact {
    /// Says everything that is wrong, or that something is not kept. Whoever implements [`Contacts`] asks this first.
    pub fn check(&self) -> Result<GivenChanges, Problem> {
        let mut wrong = Wrong::default();
        let changes = self.changes.check(&mut wrong);
        let address = self.address.as_ref();
        let address = address.and_then(|one| one.check("address", &mut wrong));
        let source = self.source.as_ref().map(|one| one.check(&mut wrong));
        if self.address.is_some() && source.is_none() {
            wrong.add("source", SOURCE_NEEDED);
        }
        wrong.or(())?;
        if let Some(source) = &source {
            may_keep_texts(changes.texts(), source)?;
        }
        let address = address.zip(source.clone());
        if let Some((address, source)) = &address {
            may_keep(address, source)?;
        }
        Ok(GivenChanges {
            changes,
            address,
            source,
        })
    }
}

/// Tags for people, and tags to take from them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangeTags {
    /// The project.
    pub project: ProjectId,
    /// The people, up to [`MAX_PEOPLE`]. Those the project does not know are left out.
    pub contacts: Vec<ContactId>,
    /// The tags they get. Two that differ only in capital letters are one.
    #[serde(default)]
    pub add: Vec<String>,
    /// The tags they lose.
    #[serde(default)]
    pub take_off: Vec<String>,
    /// Who asks.
    pub actor: Actor,
}

/// The same after the check: tags without spaces around them, each once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenTags {
    /// The tags to add.
    pub add: Vec<String>,
    /// The tags to take off.
    pub take_off: Vec<String>,
}

impl ChangeTags {
    /// Says everything that is wrong with the tags. More than [`MAX_PEOPLE`] people are a mistake of the caller. Whoever
    /// implements [`Contacts`] asks this first.
    pub fn check(&self) -> Answer<Result<GivenTags, Problem>> {
        check_count(&self.contacts, MAX_PEOPLE)?;
        let mut wrong = Wrong::default();
        let add = checked_tags("add", &self.add, &mut wrong);
        let take_off = checked_tags("take_off", &self.take_off, &mut wrong);
        Ok(wrong.or(GivenTags { add, take_off }))
    }
}

fn checked_tags(path: &str, tags: &[String], wrong: &mut Wrong) -> Vec<String> {
    let mut checked: Vec<String> = Vec::new();
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            wrong.add(path, "must hold no empty tag");
        }
        wrong.length(path, tag, TAG_LENGTH);
        if !checked.iter().any(|one| is_same_tag(one, tag)) {
            checked.push(tag.to_owned());
        }
    }
    if checked.len() > MAX_TAGS {
        wrong.add(path, format!("must be at most {MAX_TAGS} tags"));
    }
    checked
}

/// Whether two texts are one tag: capital letters make no difference.
#[must_use]
pub fn is_same_tag(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// How many people a change of tags changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TagsChanged {
    /// How many of them have other tags than before.
    pub changed: u32,
}

/// Two rows that are one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MergeContacts {
    /// The project.
    pub project: ProjectId,
    /// The one whose id and details stay.
    pub stays: ContactId,
    /// The one that goes into the other. Their id answers with the one that stays from now on.
    pub goes: ContactId,
    /// Who asks.
    pub actor: Actor,
}

contract! {
    /// The people a project knows. Every answer holds what this project learned and nothing another one did.
    pub trait Contacts = "people.contacts" @ 1, Service {
        /// The person with this address or login in this project, made when it does not know them. The same address, or the
        /// same login at the same host, is the same person in every project of the workspace. The answer never says that
        /// another project knew them: a new row starts empty and with dates of its own.
        /// A value for a field the project removed within a week refuses the whole call, so whoever brings people from a form
        /// or a file leaves such a value out.
        fn find_or_create(in transaction, FindOrCreate) -> Result<FoundPerson, Problem> as "find-or-create", resend Safe;
        /// The person of this project with this address or login, or nothing.
        fn find(FindContact) -> Option<Contact> as "find", resend Safe;
        /// The people with these ids. An id of somebody who was merged answers with the one who stayed, and an id the
        /// project does not know is left out.
        fn read(ReadContacts) -> Vec<ReadContact> as "read", resend Safe;
        /// Changes the details of one person, or gives them a new address. An empty text clears a detail.
        fn update(in transaction, UpdateContact) -> Result<Contact, Problem> as "update", resend Safe;
        /// Gives tags to people and takes tags from them. When one of them would have too many, nobody changes.
        fn tag(in transaction, ChangeTags) -> Result<TagsChanged, Problem> as "tag", resend Safe;
        /// Makes one person of two in this project. Tags, sources and logins of both stay. A detail both have stays as the
        /// one who stays has it.
        fn merge(in transaction, MergeContacts) -> Result<Contact, Problem> as "merge", resend Safe;
        /// What is needed right before a send. Only `delivery` asks this.
        fn to_send(AskContacts) -> Vec<ToSend> as "to-send", resend Safe;
        /// The proof for one personal letter to somebody who did not join anything.
        fn outreach_proof(OneContact) -> Result<OutreachProof, Problem> as "outreach-proof", resend Safe;
        /// Under which ids and addresses the project knows somebody, one answer for each question in the order asked. Only
        /// `delivery`, `inbox` and `subscribers` ask this, so that a "never again" and a "no more" hold for all of them.
        fn known_by(AskKnownBy) -> Vec<KnownBy> as "known-by", resend Safe;
        /// The same in the transaction of a change that is not saved yet.
        fn known_by_here(in transaction, AskKnownBy) -> Vec<KnownBy> as "known-by-here", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::source::{AllowsMail, Basis, SourceKind};

    const PROJECT: ProjectId = ProjectId(Uuid::from_u128(1));
    const INES: ContactId = ContactId(Uuid::from_u128(2));

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn Contacts as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("find-or-create", Resend::Safe, true),
            ("find", Resend::Safe, false),
            ("read", Resend::Safe, false),
            ("update", Resend::Safe, true),
            ("tag", Resend::Safe, true),
            ("merge", Resend::Safe, true),
            ("to-send", Resend::Safe, false),
            ("outreach-proof", Resend::Safe, false),
            ("known-by", Resend::Safe, false),
            ("known-by-here", Resend::Safe, true),
        ];
        assert_eq!(marks, expected);
        let name = <dyn Contacts as Contract>::CONTRACT.to_string();
        assert_eq!(name, "people.contacts@1");
    }

    fn typed() -> Source {
        Source {
            kind: SourceKind::Typed,
            place: "a call".to_owned(),
            host: None,
            at: datetime!(2026-03-02 09:00 UTC),
            basis: Basis::Customer,
            allows_mail: AllowsMail::Unknown,
        }
    }

    fn lines(problem: &Problem) -> Vec<String> {
        assert_eq!(problem.message, "Check the details of this person.");
        let errors = problem.errors.iter();
        let lines = errors.map(|one| format!("{}: {}", one.path, one.message));
        lines.collect()
    }

    #[test]
    fn a_new_person_is_checked_as_a_whole_and_without_empty_texts() {
        let mut wanted = FindOrCreate {
            project: PROJECT,
            whom: Whom::Address(" Ines@Example.com ".into()),
            profile: Profile {
                first_name: Some(" Ines ".to_owned()),
                last_name: Some(" ".to_owned()),
                ..Profile::default()
            },
            source: typed(),
            fill: FillRule::EmptyOnly,
            actor: Actor::LocalOwner,
        };
        let given = wanted.check().expect("a person");
        assert_eq!(given.profile.first_name.as_deref(), Some("Ines"));
        assert_eq!(given.profile.last_name, None);
        wanted.whom = Whom::Address("ines".into());
        wanted.source.kind = SourceKind::Page;
        let expected = [
            "whom.address: must be an e-mail address",
            "source.host: Say which site this address comes from.",
        ];
        assert_eq!(lines(&wanted.check().expect_err("two mistakes")), expected);
    }

    #[test]
    fn a_new_address_needs_a_source() {
        let mut update = UpdateContact {
            project: PROJECT,
            contact: INES,
            changes: Profile::default(),
            address: Some("ines@example.com".into()),
            source: None,
            actor: Actor::LocalOwner,
        };
        let refused = update.check().expect_err("no source");
        assert_eq!(lines(&refused), ["source: Say how you know this person."]);
        update.source = Some(typed());
        let given = update.check().expect("changes");
        let (address, source) = given.address.expect("the address");
        assert_eq!(address.as_str(), "ines@example.com");
        assert_eq!(source, typed());
        update.address = None;
        update.source = None;
        assert_eq!(update.check().map(|given| given.address), Ok(None));
    }

    #[test]
    fn a_tag_has_60_characters_and_a_person_50_tags() {
        let tags = |add: Vec<String>| ChangeTags {
            project: PROJECT,
            contacts: vec![INES],
            add,
            take_off: Vec::new(),
            actor: Actor::LocalOwner,
        };
        let checked = |add| tags(add).check().expect("an answer");
        let given = checked(vec![" Press ".to_owned(), "press".to_owned()]);
        assert_eq!(given.expect("tags").add, ["Press"]);
        checked(vec!["é".repeat(TAG_LENGTH)]).expect("at the edge");
        let long = checked(vec!["é".repeat(TAG_LENGTH + 1), " ".to_owned()]);
        let expected = [
            "add: must be at most 60 characters",
            "add: must hold no empty tag",
        ];
        assert_eq!(lines(&long.expect_err("too long")), expected);
        let many = |count: usize| (0..count).map(|one| format!("tag {one}")).collect();
        checked(many(MAX_TAGS)).expect("at the edge");
        checked(many(MAX_TAGS + 1)).expect_err("one more");
        let mut crowd = tags(Vec::new());
        crowd.contacts = vec![INES; MAX_PEOPLE + 1];
        let error = crowd.check().expect_err("a mistake of the caller");
        assert_eq!(error.code, "too_many");
    }

    #[test]
    fn a_question_names_no_more_people_than_its_limit() {
        let read = |count| ReadContacts {
            project: PROJECT,
            contacts: vec![INES; count],
        };
        assert_eq!(read(MAX_IDS).check(), Ok(()));
        assert!(read(MAX_IDS + 1).check().is_err());
        let ask = |count| AskContacts {
            project: PROJECT,
            contacts: vec![INES; count],
        };
        assert_eq!(ask(MAX_PEOPLE).check(), Ok(()));
        assert!(ask(MAX_PEOPLE + 1).check().is_err());
    }
}
