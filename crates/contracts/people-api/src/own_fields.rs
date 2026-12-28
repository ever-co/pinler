// SPDX-License-Identifier: Apache-2.0
//! Fields that a module answers for itself: `people.own-fields@1`.
//!
//! What a part learned about somebody is a fact and lies with the module `people`. Some fields would be too many facts,
//! such as every e-mail somebody got. The module that has those rows keeps them and declares the field here, and a rule
//! asks it like any other field. The module is asked for all people at once, never person by person.
//!
//! An answer that did not come is never read as "no": whoever asks the rule fails then and is asked again, so a mail waits
//! and goes to nobody by mistake.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, CallError, ContractRef};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::field::{FieldKind, InText, PersonField};
use crate::rule::{MAX_CONDITIONS, RuleTest};

/// How many ids one question about people somebody has in hand names at most. A person can have several.
pub const MAX_OWN_IDS: usize = 500;

/// How many people of a page one question names at most.
pub const MAX_OWN_PAGE: u32 = 20_000;

/// How many questions are asked at once at most: a condition needs up to two.
pub const MAX_OWN_QUESTIONS: usize = 2 * MAX_CONDITIONS;

/// A test that one value can pass by itself. The other tests of a rule are put together from these: "not known", "none of"
/// and "not in the last days" are true for somebody no value is known of, or because of every value they have.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum OwnTest {
    /// There is a value.
    Known,
    /// [`RuleTest::Is`].
    Is,
    /// [`RuleTest::IsOneOf`].
    IsOneOf,
    /// [`RuleTest::Contains`].
    Contains,
    /// [`RuleTest::StartsWith`].
    StartsWith,
    /// [`RuleTest::AnyOf`].
    AnyOf,
    /// [`RuleTest::Equals`].
    Equals,
    /// [`RuleTest::MoreThan`].
    MoreThan,
    /// [`RuleTest::LessThan`].
    LessThan,
    /// [`RuleTest::Before`].
    Before,
    /// [`RuleTest::After`].
    After,
    /// [`RuleTest::InLastDays`].
    InLastDays,
    /// [`RuleTest::IsYes`].
    IsYes,
}

/// One field a module answers for itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnField {
    /// The field, as a rule names it and a person reads it. It never stands in a text to the person.
    pub field: PersonField,
    /// What the module can answer about it. A rule that asks something else is refused.
    pub tests: Vec<OwnTest>,
    /// Whether the module can say who of everybody it holds for. Without it a rule with this field is asked about people
    /// somebody has in hand, and nobody can count them.
    pub counts: bool,
}

/// The fields a module answers for itself, all in one declaration, so that a rule asks each module once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnFields {
    /// Its name, such as `emails.fields`.
    pub name: DeclName,
    /// The fields.
    pub fields: Vec<OwnField>,
}

/// The question who the tests of a rule hold for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskOwnFields {
    /// The project. The workspace is that of the call, and nobody of another one is ever in an answer.
    pub project: ProjectId,
    /// The moment "in the last 7 days" goes back from. All questions of one rule have the same, also over many pages.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub now: OffsetDateTime,
    /// What is asked, at most [`MAX_OWN_QUESTIONS`].
    pub asked: Vec<OwnQuestion>,
    /// About whom.
    pub whom: OwnPeople,
}

/// One question about people.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct OwnQuestion {
    /// The field.
    pub field: DeclName,
    /// What the field is about, such as one e-mail. Without it every one counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<Uuid>,
    /// What has to be so for one value, a test that [`OwnTest::of`] knows and the field declares.
    pub test: RuleTest,
}

/// Whom a question is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OwnPeople {
    /// These, at most [`MAX_OWN_IDS`]. Every id somebody has or had stands here, and the answer names the one the rows
    /// have.
    These(Vec<ContactId>),
    /// Everybody of the project, page by page. Only a field that [`counts`](OwnField::counts) is asked so.
    Everybody {
        /// Only ids behind this one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<ContactId>,
        /// How many people of the page each question names at most, up to [`MAX_OWN_PAGE`].
        limit: u32,
    },
}

/// Who it holds for.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct OwnAnswers {
    /// For each question, in the order they were asked, the people it holds for, each once. They are named by the ids the
    /// rows have: whoever asks knows which ids are one person, and leaves out who is not in the project any more.
    pub held: Vec<Vec<ContactId>>,
    /// Everybody up to this id, with it, is answered for every question, and there may be more behind it. None: that was
    /// the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<ContactId>,
}

impl OwnTest {
    /// The test a module has to answer for this one, or nothing for a test that no single value passes.
    #[must_use]
    pub const fn of(test: &RuleTest) -> Option<Self> {
        Some(match test {
            RuleTest::Known => Self::Known,
            RuleTest::Is(_) => Self::Is,
            RuleTest::IsOneOf(_) => Self::IsOneOf,
            RuleTest::Contains(_) => Self::Contains,
            RuleTest::StartsWith(_) => Self::StartsWith,
            RuleTest::AnyOf(_) => Self::AnyOf,
            RuleTest::Equals(_) => Self::Equals,
            RuleTest::MoreThan(_) => Self::MoreThan,
            RuleTest::LessThan(_) => Self::LessThan,
            RuleTest::Before(_) => Self::Before,
            RuleTest::After(_) => Self::After,
            RuleTest::InLastDays(_) => Self::InLastDays,
            RuleTest::IsYes(_) => Self::IsYes,
            RuleTest::NotKnown | RuleTest::NoneOf(_) | RuleTest::NotInLastDays(_) => return None,
        })
    }

    /// Whether a field of this kind can be asked so.
    #[must_use]
    pub const fn fits(self, kind: &FieldKind) -> bool {
        match self {
            Self::Known => true,
            Self::Is | Self::IsOneOf | Self::Contains | Self::StartsWith => {
                matches!(kind, FieldKind::Text)
            }
            Self::AnyOf => matches!(kind, FieldKind::Choice(_) | FieldKind::Id),
            Self::Equals | Self::MoreThan | Self::LessThan => matches!(
                kind,
                FieldKind::Number | FieldKind::Cents | FieldKind::Score
            ),
            Self::Before | Self::After | Self::InLastDays => matches!(kind, FieldKind::Day),
            Self::IsYes => matches!(kind, FieldKind::YesOrNo),
        }
    }
}

impl OwnField {
    /// Whether a rule can ask it this. A test that is put together needs both of its parts.
    #[must_use]
    pub fn answers(&self, test: &RuleTest) -> bool {
        let can = |test: OwnTest| self.tests.contains(&test);
        match test {
            RuleTest::NotKnown => can(OwnTest::Known),
            RuleTest::NoneOf(_) => can(OwnTest::Known) && can(OwnTest::AnyOf),
            RuleTest::NotInLastDays(_) => can(OwnTest::Known) && can(OwnTest::InLastDays),
            test => OwnTest::of(test).is_some_and(can),
        }
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = self.field.problems();
        if self.field.in_text != InText::Never {
            problems.push("it can never stand in a text to the person".to_owned());
        }
        if self.tests.is_empty() {
            problems.push("it answers nothing".to_owned());
        }
        let kind = &self.field.kind;
        if !self.tests.iter().all(|test| test.fits(kind)) {
            problems.push("it answers something that does not fit its kind".to_owned());
        }
        let name = &self.field.name;
        let each = problems.into_iter();
        each.map(|problem| format!("{name}: {problem}")).collect()
    }
}

impl Declaration for OwnFields {
    const DECLARATION: ContractRef = ContractRef::from_static("people.own-fields", 1);
    type Asked = AskOwnFields;
    type Answer = OwnAnswers;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems: Vec<String> = self.fields.iter().flat_map(OwnField::problems).collect();
        if self.fields.is_empty() {
            problems.push("it has no fields".to_owned());
        }
        let mut names = BTreeSet::new();
        for OwnField { field, .. } in &self.fields {
            if field.name.module() != self.name.module() {
                problems.push(format!("{} belongs to another module", field.name));
            }
            if !names.insert(&field.name) {
                problems.push(format!("{} is there twice", field.name));
            }
        }
        problems
    }
}

impl OwnFields {
    /// The field with this name.
    #[must_use]
    pub fn named(&self, name: &DeclName) -> Option<&OwnField> {
        self.fields.iter().find(|one| one.field.name == *name)
    }

    /// Refuses what this declaration does not answer: all of it is a mistake of whoever asks. A module that answers asks
    /// this first.
    pub fn check(&self, asked: &AskOwnFields) -> Answer<()> {
        let refused = |log: String| Err(CallError::permanent("wrong_question", log));
        if asked.asked.len() > MAX_OWN_QUESTIONS {
            return refused(format!("{} questions at once", asked.asked.len()));
        }
        let of_everybody = match &asked.whom {
            OwnPeople::These(ids) if ids.len() > MAX_OWN_IDS => {
                return refused(format!("{} ids, and at most {MAX_OWN_IDS}", ids.len()));
            }
            OwnPeople::Everybody { limit, .. } if !(1..=MAX_OWN_PAGE).contains(limit) => {
                return refused(format!("a page of {limit}, and 1 to {MAX_OWN_PAGE}"));
            }
            OwnPeople::These(_) => false,
            OwnPeople::Everybody { .. } => true,
        };
        for OwnQuestion { field, about, test } in &asked.asked {
            let Some(own) = self.named(field) else {
                return refused(format!("{} has no field {field}", self.name));
            };
            if about.is_some() && !own.field.has_about {
                return refused(format!("{field} is about nothing"));
            }
            if OwnTest::of(test).is_none_or(|test| !own.tests.contains(&test)) {
                return refused(format!("{field} does not answer {test:?}"));
            }
            if of_everybody && !own.counts {
                return refused(format!("{field} cannot be asked about everybody"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const GOT: DeclName = DeclName::from_static("letters.got");

    fn got() -> OwnField {
        OwnField {
            field: PersonField {
                name: GOT,
                label: "got a letter".to_owned(),
                phrase: None,
                kind: FieldKind::Day,
                has_about: true,
                in_text: InText::Never,
            },
            tests: vec![OwnTest::Known, OwnTest::InLastDays],
            counts: true,
        }
    }

    fn letters(fields: Vec<OwnField>) -> OwnFields {
        OwnFields {
            name: DeclName::from_static("letters.fields"),
            fields,
        }
    }

    fn ask(question: OwnQuestion, whom: OwnPeople) -> AskOwnFields {
        AskOwnFields {
            project: ProjectId(Uuid::from_u128(1)),
            now: datetime!(2026-12-01 09:00 UTC),
            asked: vec![question],
            whom,
        }
    }

    fn question(test: RuleTest) -> OwnQuestion {
        OwnQuestion {
            field: GOT,
            about: None,
            test,
        }
    }

    #[test]
    fn a_field_answers_the_tests_that_are_put_together_from_its_own() {
        let field = got();
        for (test, is_answered) in [
            (RuleTest::Known, true),
            (RuleTest::NotKnown, true),
            (RuleTest::InLastDays(7), true),
            (RuleTest::NotInLastDays(7), true),
            (RuleTest::Before(time::macros::date!(2026 - 12 - 01)), false),
            (RuleTest::NoneOf(Vec::new()), false),
        ] {
            assert_eq!(field.answers(&test), is_answered, "{test:?}");
        }
        let without = OwnField {
            tests: vec![OwnTest::InLastDays],
            ..got()
        };
        assert!(!without.answers(&RuleTest::NotInLastDays(7)));
    }

    #[test]
    fn a_declaration_that_contradicts_itself_is_named() {
        assert_eq!(letters(vec![got()]).problems(), [] as [String; 0]);
        assert_eq!(letters(Vec::new()).problems(), ["it has no fields"]);
        let mut wrong = got();
        wrong.field.in_text = InText::Ask;
        wrong.tests.push(OwnTest::IsYes);
        let mut other = got();
        other.field.name = DeclName::from_static("notes.seen");
        other.tests.clear();
        let expected = [
            "letters.got: it can never stand in a text to the person",
            "letters.got: it answers something that does not fit its kind",
            "notes.seen: it answers nothing",
            "notes.seen belongs to another module",
            "letters.got is there twice",
        ];
        assert_eq!(letters(vec![wrong, other, got()]).problems(), expected);
    }

    #[test]
    fn a_question_nobody_answers_is_a_mistake_of_whoever_asks() {
        let fields = letters(vec![got()]);
        let everybody = |limit| OwnPeople::Everybody { after: None, limit };
        let these = |count: usize| OwnPeople::These(vec![ContactId(Uuid::nil()); count]);
        let known = || question(RuleTest::Known);
        for whom in [everybody(MAX_OWN_PAGE), these(MAX_OWN_IDS), these(0)] {
            assert_eq!(fields.check(&ask(known(), whom)), Ok(()));
        }
        let unknown = OwnQuestion {
            field: DeclName::from_static("letters.lost"),
            ..known()
        };
        let one_by_one = letters(vec![OwnField {
            counts: false,
            ..got()
        }]);
        assert_eq!(one_by_one.check(&ask(known(), these(1))), Ok(()));
        for (fields, asked) in [
            (&fields, ask(known(), everybody(0))),
            (&fields, ask(known(), everybody(MAX_OWN_PAGE + 1))),
            (&fields, ask(known(), these(MAX_OWN_IDS + 1))),
            (&fields, ask(unknown, these(1))),
            (&fields, ask(question(RuleTest::NotKnown), these(1))),
            (&fields, ask(question(RuleTest::IsYes(true)), these(1))),
            (&one_by_one, ask(known(), everybody(1))),
        ] {
            let refused = fields.check(&asked).expect_err("a mistake");
            assert_eq!(refused.code, "wrong_question", "{asked:?}");
        }
    }
}
