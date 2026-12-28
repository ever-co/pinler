// SPDX-License-Identifier: Apache-2.0
//! The service `people.facts@1`: what the parts know about a person, each with where and when it was seen.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::address_rules::may_keep_texts;
use crate::check::Wrong;
use crate::contacts::{MAX_IDS, check_count};
use crate::field::{FactValue, NOT_ABOUT, PersonField};
use crate::refusals::check_facts;
use crate::source::Source;

/// How many facts one call writes at most.
pub const MAX_FACTS: usize = 50;

/// How many facts a person has in a project at most.
pub const FACTS_OF_ONE: usize = 200;

/// How many names one question asks for at most.
pub const MAX_NAMES: usize = 20;

/// The module whose fields a person fills by hand, or a program does for them.
const OWN_MODULE: &str = "people";

ever_pinler_core::id_type!(
    /// One fact about one person.
    FactId
);

/// Something a part learned about a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewFact {
    /// Which field, as the part declared it.
    pub name: DeclName,
    /// What it is.
    pub value: FactValue,
    /// What it is about, for a field of which a person can have several, such as one for each product.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<Uuid>,
    /// Where it was seen.
    pub source: Source,
    /// When it was seen, which may be before it is written.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub observed_at: OffsetDateTime,
    /// After this time it no longer counts.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub ends_at: Option<OffsetDateTime>,
}

/// Facts about one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PutFacts {
    /// The project.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
    /// The facts, at most [`MAX_FACTS`].
    pub facts: Vec<NewFact>,
    /// Who writes them. A module writes only the fields it declared itself.
    pub actor: Actor,
}

/// The question what is known about people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadFacts {
    /// The project.
    pub project: ProjectId,
    /// The people, at most [`MAX_IDS`].
    pub contacts: Vec<ContactId>,
    /// The fields, at most [`MAX_NAMES`].
    pub names: Vec<DeclName>,
}

/// A fact as it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Fact {
    /// Its id.
    pub id: FactId,
    /// What was seen, where and when.
    #[serde(flatten)]
    pub fact: NewFact,
}

/// What is known about one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FactsOfOne {
    /// The id that was asked about.
    pub asked: ContactId,
    /// What still counts, by name.
    pub facts: Vec<Fact>,
}

impl NewFact {
    /// Whether it takes the place of this one: the same field about the same thing, seen at the same time or later. What was
    /// seen earlier never does, also when it comes later.
    #[must_use]
    pub fn replaces(&self, known: &Self) -> bool {
        let is_same = (&self.name, self.about) == (&known.name, known.about);
        is_same && self.observed_at >= known.observed_at
    }

    /// Whether it still counts at this time.
    #[must_use]
    pub fn counts_at(&self, now: OffsetDateTime) -> bool {
        self.ends_at.is_none_or(|end| now < end)
    }

    fn check(&self, path: &str, declared: Option<&PersonField>, wrong: &mut Wrong) -> Source {
        match declared {
            None => wrong.add(&format!("{path}.name"), "is not a fact any part declares"),
            Some(field) => {
                if let Some(why) = field.refuses(&self.value) {
                    wrong.add(&format!("{path}.value"), why);
                }
                if self.about.is_some() && !field.has_about {
                    wrong.add(&format!("{path}.about"), NOT_ABOUT);
                }
            }
        }
        self.source.check_at(&format!("{path}.source"), wrong)
    }

    fn text(&self) -> Option<&str> {
        match &self.value {
            FactValue::Text(text) | FactValue::Choice(text) => Some(text),
            _ => None,
        }
    }
}

impl PutFacts {
    /// Says everything that is wrong, or that an address is not kept, and answers the facts as they are kept. `declared`
    /// are the fields the parts declare. More than [`MAX_FACTS`] are a mistake of the caller. Whoever implements [`Facts`]
    /// asks this first.
    pub fn check(&self, declared: &[PersonField]) -> Answer<Result<Vec<NewFact>, Problem>> {
        checked_facts(&self.facts, &self.actor, declared, check_facts)
    }
}

/// The check of facts about a person or a company, each with its own refusal.
pub(crate) fn checked_facts(
    facts: &[NewFact],
    actor: &Actor,
    declared: &[PersonField],
    refusal: fn(Vec<FieldProblem>) -> Problem,
) -> Answer<Result<Vec<NewFact>, Problem>> {
    if facts.len() > MAX_FACTS {
        let log = format!("{} facts, and at most {MAX_FACTS} are taken", facts.len());
        return Err(CallError::permanent("too_many", log));
    }
    let mut wrong = Wrong::default();
    let mut checked = Vec::new();
    for (index, fact) in facts.iter().enumerate() {
        let mut fields = declared.iter();
        let field = fields.find(|field| field.name == fact.name && may_write(actor, field));
        let source = fact.check(&format!("facts.{index}"), field, &mut wrong);
        checked.push(NewFact {
            source,
            ..fact.clone()
        });
    }
    let mut kept = wrong.or_with((), refusal);
    for fact in &checked {
        kept = kept.and_then(|()| may_keep_texts(fact.text(), &fact.source));
    }
    Ok(kept.map(|()| checked))
}

/// A module writes what it declared. A person writes the fields of the people themselves, and so do a key and an
/// assistant.
fn may_write(actor: &Actor, field: &PersonField) -> bool {
    let owner = match actor {
        Actor::Module(module) => module.as_str(),
        Actor::Person(_)
        | Actor::LocalOwner
        | Actor::Key { .. }
        | Actor::OperatorKey
        | Actor::Assistant { .. } => OWN_MODULE,
    };
    field.name.module() == owner
}

impl ReadFacts {
    /// Refuses more than [`MAX_IDS`] people or [`MAX_NAMES`] fields. Whoever implements [`Facts`] asks this first.
    pub fn check(&self) -> Answer<()> {
        check_count(&self.contacts, MAX_IDS)?;
        if self.names.len() <= MAX_NAMES {
            return Ok(());
        }
        let log = format!(
            "{} names, and at most {MAX_NAMES} are taken",
            self.names.len()
        );
        Err(CallError::permanent("too_many", log))
    }
}

contract! {
    /// What the parts know about the people of a project.
    pub trait Facts = "people.facts" @ 1, Service {
        /// Writes facts about one person, all or none. A newer one replaces the older one with the same name about the same
        /// thing. For each it answers the id of the fact that stands there now, which is another one when that is newer.
        /// Whoever takes a fact back writes it once more with an end that has passed.
        fn put(in transaction, PutFacts) -> Result<Vec<FactId>, Problem> as "put", resend Safe;
        /// What is known about people, in their order. Whoever the project does not know is left out, and so is a fact that
        /// ended.
        fn read(ReadFacts) -> Vec<FactsOfOne> as "read", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::id::{KeyId, PersonId};
    use ever_pinler_core::name::ModuleId;
    use time::Duration;
    use time::macros::datetime;

    use super::*;
    use crate::field::{FieldKind, InText};
    use crate::source::{AllowsMail, Basis, SourceKind};

    const NOW: OffsetDateTime = datetime!(2026-12-01 09:00 UTC);
    const NOT_KEPT: &str = "address_not_kept";

    fn field(name: &'static str, kind: FieldKind) -> PersonField {
        PersonField {
            name: DeclName::from_static(name),
            label: "field".to_owned(),
            phrase: None,
            kind,
            has_about: false,
            in_text: InText::Ask,
        }
    }

    fn declared() -> Vec<PersonField> {
        vec![
            field("scoring.score", FieldKind::Score),
            field("signals.said", FieldKind::Text),
            field("people.role", FieldKind::Text),
        ]
    }

    fn read_at(host: &str) -> Source {
        Source {
            kind: SourceKind::Page,
            place: "a page".to_owned(),
            host: Some(host.to_owned()),
            at: NOW,
            basis: Basis::None,
            allows_mail: AllowsMail::Unknown,
        }
    }

    fn fact(name: &'static str, value: FactValue) -> NewFact {
        NewFact {
            name: DeclName::from_static(name),
            value,
            about: None,
            source: read_at("bakery.example.com"),
            observed_at: NOW,
            ends_at: None,
        }
    }

    fn text(text: &str) -> FactValue {
        FactValue::Text(text.to_owned())
    }

    fn put(module: &'static str, facts: Vec<NewFact>) -> PutFacts {
        PutFacts {
            project: ProjectId(Uuid::from_u128(1)),
            contact: ContactId(Uuid::from_u128(2)),
            facts,
            actor: Actor::Module(ModuleId::from_static(module)),
        }
    }

    /// The code of the refusal, with the place and the sentence of each thing that is wrong.
    fn refused(put: &PutFacts) -> (String, Vec<(String, String)>) {
        let checked = put.check(&declared()).expect("no mistake of the caller");
        let problem = checked.expect_err("a refusal");
        let errors = problem.errors.into_iter();
        let errors = errors.map(|one| (one.path, one.message)).collect();
        (problem.code.into_owned(), errors)
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn Facts as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [("put", Resend::Safe, true), ("read", Resend::Safe, false)];
        assert_eq!(marks, expected);
        let name = <dyn Facts as Contract>::CONTRACT.to_string();
        assert_eq!(name, "people.facts@1");
    }

    #[test]
    fn what_was_seen_earlier_never_replaces_what_was_seen_later() {
        let known = fact("signals.said", text("They look for an editor."));
        let at = |ago: Duration| NewFact {
            observed_at: NOW - ago,
            ..known.clone()
        };
        assert!(!at(Duration::SECOND).replaces(&known), "it comes too late");
        assert!(known.replaces(&at(Duration::SECOND)));
        assert!(known.replaces(&known), "the same call once more");
        let elsewhere = NewFact {
            about: Some(Uuid::from_u128(7)),
            ..known.clone()
        };
        assert!(!elsewhere.replaces(&known), "about something else");
        let other = fact("signals.wrote", text("Hello"));
        assert!(!other.replaces(&known));
    }

    #[test]
    fn a_fact_counts_until_it_ends() {
        let ends = NewFact {
            ends_at: Some(NOW),
            ..fact("signals.said", text("Hiring"))
        };
        assert!(ends.counts_at(NOW - Duration::SECOND));
        assert!(!ends.counts_at(NOW));
        assert!(fact("signals.said", text("Hiring")).counts_at(NOW));
    }

    #[test]
    fn a_module_writes_only_the_fields_it_declared() {
        let score = fact("scoring.score", FactValue::Number(80));
        let own = put("scoring", vec![score.clone()]);
        assert_eq!(own.check(&declared()), Ok(Ok(vec![score.clone()])));
        let unknown = fact("signals.unknown", text("Hello"));
        let (code, errors) = refused(&put("signals", vec![score, unknown]));
        assert_eq!(code, "validation_failed");
        let sentence = "is not a fact any part declares";
        let expected = ["facts.0.name", "facts.1.name"];
        let expected = expected.map(|path| (path.to_owned(), sentence.to_owned()));
        assert_eq!(errors, expected);
    }

    #[test]
    fn a_person_writes_the_fields_of_the_people() {
        let person = Actor::Person(PersonId(Uuid::from_u128(3)));
        let key = Actor::Key {
            key: KeyId(Uuid::from_u128(4)),
            made_by: None,
        };
        for actor in [person, key, Actor::LocalOwner] {
            let role = fact("people.role", text("Baker"));
            let by_hand = PutFacts {
                actor: actor.clone(),
                ..put("people", vec![role.clone()])
            };
            assert_eq!(by_hand.check(&declared()), Ok(Ok(vec![role])));
            let score = fact("scoring.score", FactValue::Number(100));
            let worked_out = PutFacts {
                actor,
                ..put("people", vec![score])
            };
            assert_eq!(refused(&worked_out).1.len(), 1);
        }
    }

    #[test]
    fn everything_that_is_wrong_is_said_at_once() {
        let score = fact("scoring.score", FactValue::Number(101));
        let nowhere = NewFact {
            source: Source {
                host: None,
                ..read_at("bakery.example.com")
            },
            ..fact("scoring.score", FactValue::Number(1))
        };
        let for_a_product = NewFact {
            about: Some(Uuid::from_u128(7)),
            ..fact("scoring.score", FactValue::Number(1))
        };
        let (_, errors) = refused(&put("scoring", vec![score, nowhere, for_a_product]));
        let paths: Vec<&str> = errors.iter().map(|one| one.0.as_str()).collect();
        let expected = ["facts.0.value", "facts.1.source.host", "facts.2.about"];
        assert_eq!(paths, expected);
        assert_eq!(errors[2].1, "cannot be given for this field");
        let mut declared = declared();
        declared[0].has_about = true;
        let one_each = NewFact {
            about: Some(Uuid::from_u128(7)),
            ..fact("scoring.score", FactValue::Number(1))
        };
        let one_each = put("scoring", vec![one_each]).check(&declared);
        assert!(one_each.expect("an answer").is_ok(), "one for each product");
    }

    #[test]
    fn an_address_read_at_a_host_of_source_code_is_not_kept_in_a_fact() {
        let from_there = |value: &str| NewFact {
            source: read_at("github.com"),
            ..fact("signals.said", text(value))
        };
        let with_address = put("signals", vec![from_there("Write to ada@example.com")]);
        assert_eq!(refused(&with_address).0, NOT_KEPT);
        let without = put("signals", vec![from_there("Looks for an editor")]);
        assert!(without.check(&declared()).expect("an answer").is_ok());
        let elsewhere = fact("signals.said", text("Write to ada@example.com"));
        let elsewhere = put("signals", vec![elsewhere]);
        assert!(elsewhere.check(&declared()).expect("an answer").is_ok());
    }

    #[test]
    fn more_than_a_call_holds_is_a_mistake_of_the_caller() {
        let one = fact("signals.said", text("Hello"));
        let code = |count: usize| {
            let asked = put("signals", vec![one.clone(); count]);
            asked.check(&declared()).err().map(|error| error.code)
        };
        assert_eq!(code(MAX_FACTS), None);
        assert_eq!(code(MAX_FACTS + 1).as_deref(), Some("too_many"));
        let read = |people: usize, names: usize| {
            let asked = ReadFacts {
                project: ProjectId(Uuid::from_u128(1)),
                contacts: vec![ContactId(Uuid::from_u128(2)); people],
                names: vec![DeclName::from_static("signals.said"); names],
            };
            asked.check().is_ok()
        };
        assert!(read(MAX_IDS, MAX_NAMES));
        assert!(!read(MAX_IDS + 1, 1));
        assert!(!read(1, MAX_NAMES + 1));
    }
}
