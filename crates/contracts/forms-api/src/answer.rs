// SPDX-License-Identifier: Apache-2.0
//! What somebody sent.

use std::collections::BTreeMap;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::form::FormId;

ever_pinler_core::id_type!(
    /// What one person sent with a form at one time. They sort by the time they came.
    FormAnswerId
);

/// How many answers one call reads at most.
pub const MAX_ANSWERS: usize = 100;

/// Some answers are wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadAnswers {
    /// The project.
    pub project: ProjectId,
    /// The answers, at most [`MAX_ANSWERS`].
    pub answers: Vec<FormAnswerId>,
    /// Who wants to read what stands in them. The values come only for somebody who may see people. Left out: nobody reads
    /// them, and none come.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values_for: Option<Actor>,
}

/// An answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FormAnswer {
    /// The answer.
    pub id: FormAnswerId,
    /// The form.
    pub form: FormId,
    /// The version it was sent for.
    pub version: u32,
    /// When it came.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// The language of the page.
    pub language: Language,
    /// The person, when it names one who was not erased.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// Where they came from, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival: Option<Arrival>,
    /// What they answered, in the order of the form. Left out when nobody may read it who asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<AnsweredField>>,
}

/// Where somebody came from who opened a page. It never holds an address with a query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Arrival {
    /// The marks of the link, by their name: `source`, `medium`, `campaign`, `content` and `term`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub marks: BTreeMap<String, String>,
    /// The host of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The path of the page they opened, without its query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// One field of an answer. A field that did not show, or was left empty, has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AnsweredField {
    /// The name of the field in its form.
    pub field: String,
    /// What it asked then, in the language of the answer.
    pub label: String,
    /// The answer.
    pub value: AnsweredValue,
}

/// What stands in one field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AnsweredValue {
    /// A text, a number or a day, as it was typed.
    Text(String),
    /// A tick, set or not.
    Tick(bool),
    /// The choices that were taken.
    Choices(Vec<String>),
}
