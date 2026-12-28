// SPDX-License-Identifier: Apache-2.0
//! The service `turns.list@1` and what its methods take.

use std::collections::BTreeMap;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, Nothing};
use ever_pinler_core::id::{ContactId, PersonId};
use ever_pinler_core::name::TurnKind;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::form::TurnForm;
use crate::sentence::{VALUE_LENGTH, places};
use crate::turn::{HowClosed, Turn};

/// How many rows one answer of `waiting` holds at most.
pub const MAX_WAITING: u32 = 100;

/// A record that waits for a person from now on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenTurn {
    /// The kind of row, declared by the module of the record.
    pub kind: TurnKind,
    /// What it is about.
    pub record: RecordRef,
    /// The project it belongs to.
    pub project: ProjectId,
    /// The words for the places of the sentence, each up to [`VALUE_LENGTH`] characters.
    pub values: BTreeMap<String, String>,
    /// When it has to be decided, if it has a time.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub due_at: Option<OffsetDateTime>,
    /// Who it is about, when it is about one person outside the workspace. A row whose values name such a person always says
    /// it ([`TurnForm::names_a_person`]): when they are erased, their rows go too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// Whom it is meant for. Everybody who may decide it sees it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_whom: Option<PersonId>,
}

impl OpenTurn {
    /// The row without spaces around its values, or everything that is wrong with it. `form` is what the module declared
    /// for this kind. Whoever implements [`TurnsList`] asks this first.
    ///
    /// A record that is not of this kind of row, or a name without the person it belongs to, is a mistake of the caller, and
    /// no person can do anything about it.
    pub fn check(mut self, form: &TurnForm) -> Answer<Result<Self, Problem>> {
        let is_of_form = self.record.module.as_str() == self.kind.module()
            && self.record.kind == form.record
            && self.kind == form.kind;
        if !is_of_form {
            let log = format!("a row {} about {}", self.kind, self.record);
            return Err(CallError::permanent("wrong_record", log));
        }
        if form.names_a_person && self.contact.is_none() {
            let log = format!(
                "a row {} about {} does not say whom it names",
                self.kind, self.record
            );
            return Err(CallError::permanent("no_contact", log));
        }
        for value in self.values.values_mut() {
            *value = value.trim().to_owned();
        }
        let wrong = wrong_values(&self.values, form);
        Ok(if wrong.is_empty() {
            Ok(self)
        } else {
            Err(check_row(wrong))
        })
    }
}

fn wrong_values(values: &BTreeMap<String, String>, form: &TurnForm) -> Vec<FieldProblem> {
    let places = places(&form.sentence).unwrap_or_default();
    let is_empty = |name: &str| values.get(name).is_none_or(String::is_empty);
    let missing = places.iter().filter(|name| is_empty(name));
    let missing = missing.map(|name| wrong(name, "is missing".to_owned()));
    let extra = values.keys().filter(|name| !places.contains(name.as_str()));
    let extra = extra.map(|name| wrong(name, "stands nowhere in the sentence".to_owned()));
    let long = values
        .iter()
        .filter(|(_, value)| value.chars().count() > VALUE_LENGTH);
    let long =
        long.map(|(name, _)| wrong(name, format!("must be at most {VALUE_LENGTH} characters")));
    missing.chain(extra).chain(long).collect()
}

fn wrong(name: &str, message: String) -> FieldProblem {
    FieldProblem {
        path: format!("values.{name}"),
        message,
    }
}

/// The refusal for a row whose values break their rules.
#[must_use]
pub fn check_row(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the row.", errors)
}

/// The error for a kind no module of this build declares.
#[must_use]
pub fn unknown_kind(kind: &TurnKind) -> CallError {
    CallError::permanent("unknown_kind", format!("no module declares the row {kind}"))
}

/// The end of the waiting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CloseTurn {
    /// The kind of row.
    pub kind: TurnKind,
    /// What it was about.
    pub record: RecordRef,
    /// How it ended.
    pub how: HowClosed,
    /// Who ends it.
    pub actor: Actor,
}

/// The question what waits for somebody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskWaiting {
    /// The project.
    pub project: ProjectId,
    /// Who asks. The answer holds what they may decide.
    pub who: Actor,
    /// How many, 1 to [`MAX_WAITING`].
    pub limit: u32,
}

impl AskWaiting {
    /// Refuses a number outside its limits. Whoever implements [`TurnsList`] asks this first.
    pub fn check(&self) -> Answer<()> {
        if (1..=MAX_WAITING).contains(&self.limit) {
            return Ok(());
        }
        let log = format!("{} rows, and 1 to {MAX_WAITING} are given", self.limit);
        Err(CallError::permanent("out_of_range", log))
    }
}

contract! {
    /// The rows that wait for a person in the workspace a call is for.
    pub trait TurnsList = "turns.list" @ 1, Service {
        /// Opens the row of this record, or brings it up to date: one kind and one record have one row.
        ///
        /// A row a person closed as [`HowClosed::NotNeeded`] stays closed while the values are the same, and comes back
        /// when they changed. Changed values also end a time the row was put off to. A row that was closed in another way
        /// opens again.
        fn open(in transaction, OpenTurn) -> Result<Turn, Problem> as "open", resend Safe;
        /// Closes the row of this record. A row that is not there is fine.
        ///
        /// Closing one that a person put away as not needed says that its reason is over, so the next `open` is a new
        /// occasion, also with the same values.
        fn close(in transaction, CloseTurn) -> Nothing as "close", resend Safe;
        /// What waits in a project and this person may decide, in the order of the list. A row that was put off is left
        /// out until its time.
        fn waiting(AskWaiting) -> Vec<Turn> as "waiting", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use uuid::Uuid;

    use super::*;
    use crate::testing::{NEEDS_ANSWER, forms, open_about};

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn TurnsList as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("open", Resend::Safe, true),
            ("close", Resend::Safe, true),
            ("waiting", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn TurnsList as Contract>::CONTRACT.to_string();
        assert_eq!(name, "turns.list@1");
    }

    fn refused(open: OpenTurn) -> Vec<String> {
        let checked = open.check(&forms()[0]).expect("a row of this kind");
        let problem = checked.expect_err("something is wrong");
        assert_eq!((problem.status, &*problem.code), (400, "validation_failed"));
        assert_eq!(problem.message, "Check the row.");
        let lines = problem.errors.iter();
        let lines = lines.map(|one| format!("{}: {}", one.path, one.message));
        lines.collect()
    }

    #[test]
    fn a_value_has_120_characters_and_a_place_in_the_sentence() {
        let project = ProjectId(Uuid::nil());
        let mut open = open_about(&NEEDS_ANSWER, project, 1);
        open.values
            .insert("question".to_owned(), "é".repeat(VALUE_LENGTH));
        open.clone()
            .check(&forms()[0])
            .expect("a row")
            .expect("at the edge");
        open.values
            .insert("question".to_owned(), "é".repeat(VALUE_LENGTH + 1));
        assert_eq!(
            refused(open.clone()),
            ["values.question: must be at most 120 characters"]
        );
        open.values = BTreeMap::from([
            ("name".to_owned(), " ".to_owned()),
            ("other".to_owned(), "x".to_owned()),
        ]);
        let expected = [
            "values.name: is missing",
            "values.question: is missing",
            "values.other: stands nowhere in the sentence",
        ];
        assert_eq!(refused(open), expected);
    }

    #[test]
    fn a_row_that_says_nothing_of_a_person_reads_as_before() {
        let open = OpenTurn {
            contact: None,
            ..open_about(&NEEDS_ANSWER, ProjectId(Uuid::nil()), 1)
        };
        let written = serde_json::to_value(&open).expect("JSON");
        assert_eq!(written.get("contact"), None);
        let back: OpenTurn = serde_json::from_value(written).expect("a row");
        assert_eq!(back, open);
    }

    #[test]
    fn a_record_of_another_kind_is_a_mistake_of_the_caller() {
        let project = ProjectId(Uuid::nil());
        let mut open = open_about(&NEEDS_ANSWER, project, 1);
        open.record.kind = ever_pinler_core::record::RecordKind::from_static("other");
        let error = open.check(&forms()[0]).expect_err("a mistake");
        assert_eq!(error.code, "wrong_record");
    }
}
