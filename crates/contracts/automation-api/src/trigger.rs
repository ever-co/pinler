// SPDX-License-Identifier: Apache-2.0
//! What can start an automation.

use ever_pinler_catalog_api::{Field, Fields, Named};
use ever_pinler_core::contract::{Answer, ContractRef};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{DeclName, EventType};
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_events_api::EventEnvelope;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::form::{Settings, SettingsForm};
use crate::words::{mistake, problem_of_words, wrong_answer};

/// Something that can start an automation: `automation.trigger@1`. The engine hears the event, asks the module that declared
/// this what it was about, and compares the values with the settings of each automation, see [`fits`](crate::fits).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TriggerDecl {
    /// Its name, such as `subscribers.confirmed`. An automation keeps it.
    pub name: DeclName,
    /// What a person reads in the list, such as "Somebody confirms an audience".
    pub words: String,
    /// The event, one of the same module, because only the owner of an event knows what it is about.
    pub event: EventType,
    /// What a person can set, such as which audience. Every setting is one of the values in [`gives`](Self::gives).
    pub form: SettingsForm,
    /// Whether it brings a person. Without one no step that needs a person can follow.
    pub brings: BringsPerson,
    /// What it tells of what happened, for its settings, for a question in the automation and for a text.
    #[serde(default, skip_serializing_if = "Named::is_empty")]
    pub gives: Named<Field>,
    /// Whether it has to know which settings somebody uses, such as a segment that is counted only while an automation waits
    /// for people in it.
    #[serde(default)]
    pub follows: bool,
}

/// Whether a start brings a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum BringsPerson {
    /// Each time.
    Always,
    /// Sometimes, such as a form that need not ask for an address. The automation is not for the others.
    WhenKnown,
    /// Never.
    Never,
}

/// What the engine asks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TriggerAsked {
    /// What was this event about? It gets the same event more than once.
    Happened(Box<EventEnvelope>),
    /// What do these settings mean?
    Describe {
        /// The project of the automation.
        project: ProjectId,
        /// What a person set so far. They can be wrong.
        settings: Settings,
    },
    /// An automation with these settings starts or ends. Asked only of one that [`follows`](TriggerDecl::follows), in the
    /// transaction of the engine, and as often as it likes.
    Follow {
        /// The project of the automation.
        project: ProjectId,
        /// What a person set.
        settings: Settings,
        /// Whether somebody uses them from now on.
        on: bool,
    },
}

/// What the module answers, each to its question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TriggerTold {
    /// What happened. Nothing when this event starts nothing, such as an answer that came by itself.
    Happened(Option<Start>),
    /// What the settings mean.
    Described(TriggerDescribed),
    /// It knows.
    Followed,
}

/// What happened, and to whom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Start {
    /// The project it happened in.
    pub project: ProjectId,
    /// The person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// The record it is about, which the page opens. A start about a mail, such as a link that somebody follows, names the
    /// mail itself: `delivery:message:<id>`, and not what the mail was for. [`StepResult::Done`] names the same one, so
    /// "if they follow a link of step 2" compares the two.
    ///
    /// [`StepResult::Done`]: crate::StepResult::Done
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<RecordRef>,
    /// When it happened, which can be before the event was sent.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// What is known of it, by the names in [`gives`](TriggerDecl::gives). One that is not known is left out.
    #[serde(default, skip_serializing_if = "Settings::is_empty")]
    pub values: Settings,
}

/// What the settings of a start mean.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TriggerDescribed {
    /// The sentence of the row, such as "Somebody confirms Product news". It is there for wrong settings too.
    pub sentence: String,
    /// What is wrong with the settings, each at the name of its field. The form was checked before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<FieldProblem>,
    /// How often it happened in the last 30 days with these settings. Left out when nobody counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_30_days: Option<u64>,
}

impl Declaration for TriggerDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("automation.trigger", 1);
    type Asked = TriggerAsked;
    type Answer = TriggerTold;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::from_iter(problem_of_words(&self.words));
        if self.event.module() != self.name.module() {
            problems.push(format!("the event {} is of another module", self.event));
        }
        problems.extend(self.form.problems());
        for name in self.form.fields.properties.names() {
            if !self.gives.contains(name) {
                let problem = format!("its setting {name} is none of the values it gives");
                problems.push(problem);
            }
        }
        problems
    }
}

impl TriggerDecl {
    /// Whether a start is what the declaration says. The engine asks this before it lets somebody in.
    pub fn check(&self, start: &Start) -> Answer<()> {
        let wrong = |what: &str| Err(mistake("wrong_start", &self.name, what));
        match (self.brings, start.contact) {
            (BringsPerson::Always, None) => return wrong("it brings a person each time"),
            (BringsPerson::Never, Some(_)) => return wrong("it never brings a person"),
            _ => {}
        }
        let values = Fields::of(self.gives.clone()).problems(&start.values);
        match values.first() {
            None => Ok(()),
            Some(problem) => wrong(&format!("{} {}", problem.path, problem.message)),
        }
    }
}

impl TriggerTold {
    /// The answer to [`TriggerAsked::Happened`] from the start with this name.
    pub fn happened(self, name: &DeclName) -> Answer<Option<Start>> {
        match self {
            Self::Happened(start) => Ok(start),
            _ => Err(wrong_answer(name)),
        }
    }

    /// The answer to [`TriggerAsked::Describe`] from the start with this name.
    pub fn described(self, name: &DeclName) -> Answer<TriggerDescribed> {
        match self {
            Self::Described(described) => Ok(described),
            _ => Err(wrong_answer(name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_catalog_api::FieldKind;
    use serde_json::json;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    fn text(title: &str) -> Field {
        Field::new(FieldKind::String, title)
    }

    fn confirmed() -> TriggerDecl {
        TriggerDecl {
            name: DeclName::from_static("subscribers.confirmed"),
            words: "Somebody confirms an audience".to_owned(),
            event: EventType::from_static("subscribers.membership.confirmed.v1"),
            form: SettingsForm::none().with("audience", text("Audience")),
            brings: BringsPerson::Always,
            gives: Named::from_iter([("audience".to_owned(), text("Audience"))]),
            follows: false,
        }
    }

    fn start(contact: Option<ContactId>, values: serde_json::Value) -> Start {
        Start {
            project: ProjectId(Uuid::from_u128(1)),
            contact,
            record: None,
            at: datetime!(2026-12-01 09:00 UTC),
            values: serde_json::from_value(values).expect("an object"),
        }
    }

    #[test]
    fn a_start_is_declared_and_says_what_contradicts_itself() {
        assert_eq!(TriggerDecl::DECLARATION.to_string(), "automation.trigger@1");
        assert_eq!(confirmed().problems(), [] as [&str; 0]);
        let wrong = TriggerDecl {
            words: "é".repeat(WORDS + 1),
            event: EventType::from_static("delivery.message.sent.v1"),
            form: SettingsForm::none().with("language", text("Language")),
            ..confirmed()
        };
        let expected = [
            "its words need 1 to 120 characters",
            "the event delivery.message.sent.v1 is of another module",
            "its setting language is none of the values it gives",
        ];
        assert_eq!(wrong.problems(), expected);
    }

    const WORDS: usize = crate::WORDS_LENGTH;

    #[test]
    fn what_happened_is_held_to_the_declaration() {
        let ines = Some(ContactId(Uuid::from_u128(2)));
        let fine = json!({ "audience": "a1" });
        let decl = |brings| TriggerDecl {
            brings,
            ..confirmed()
        };
        let table = [
            (BringsPerson::Always, ines, fine.clone(), None),
            (BringsPerson::Always, ines, json!({}), None),
            (BringsPerson::WhenKnown, None, fine.clone(), None),
            (BringsPerson::WhenKnown, ines, fine.clone(), None),
            (BringsPerson::Never, None, fine.clone(), None),
            (
                BringsPerson::Always,
                None,
                fine.clone(),
                Some("it brings a person each time"),
            ),
            (
                BringsPerson::Never,
                ines,
                fine,
                Some("it never brings a person"),
            ),
            (
                BringsPerson::Always,
                ines,
                json!({ "audience": 7 }),
                Some("audience must be a text"),
            ),
            (
                BringsPerson::Always,
                ines,
                json!({ "name": "Ines" }),
                Some("name is not known here"),
            ),
        ];
        for (brings, contact, values, problem) in table {
            let checked = decl(brings).check(&start(contact, values));
            let told = checked.map_err(|mistake| (mistake.code.into_owned(), mistake.log));
            let expected = problem.map_or(Ok(()), |problem| {
                let log = format!("subscribers.confirmed: {problem}");
                Err(("wrong_start".to_owned(), log))
            });
            assert_eq!(told, expected);
        }
    }

    #[test]
    fn an_answer_belongs_to_its_question() {
        let name = confirmed().name;
        let nothing = TriggerTold::Happened(None);
        assert_eq!(nothing.clone().happened(&name), Ok(None));
        let mistake = nothing.described(&name).expect_err("another question");
        assert_eq!(mistake.code, "wrong_answer");
        let mistake = TriggerTold::Followed.happened(&name);
        assert_eq!(mistake.expect_err("another question").code, "wrong_answer");
    }

    #[test]
    fn questions_and_answers_have_a_json_form() {
        let follow = TriggerAsked::Follow {
            project: ProjectId(Uuid::from_u128(1)),
            settings: Settings::new(),
            on: true,
        };
        let json = serde_json::to_value(&follow).expect("JSON");
        let project = Uuid::from_u128(1);
        let expected = json!({ "follow": { "project": project, "settings": {}, "on": true } });
        assert_eq!(json, expected);
        let told = TriggerTold::Happened(Some(start(None, json!({ "audience": "a1" }))));
        let json = serde_json::to_value(&told).expect("JSON");
        assert_eq!(json["happened"]["at"], "2026-12-01T09:00:00Z");
        let back: TriggerTold = serde_json::from_value(json).expect("the same answer");
        assert_eq!(back, told);
    }
}
