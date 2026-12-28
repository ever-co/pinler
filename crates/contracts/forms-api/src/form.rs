// SPDX-License-Identifier: Apache-2.0
//! A form, as other modules know it.

use ever_pinler_core::language::Language;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

ever_pinler_core::id_type!(
    /// A form with the page around it.
    FormId
);

/// How many forms one answer lists at most, the newest first.
pub const MAX_FORMS: usize = 100;

/// Where a form stands.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum FormState {
    /// Somebody writes it. The public finds nothing.
    Draft,
    /// It waits for the yes of a person.
    WaitsForYes,
    /// It has the yes and opens on its day.
    Planned,
    /// People can fill it in.
    Open,
    /// It takes nothing more, and its page says so.
    Closed,
    /// Its page is gone.
    Offline,
}

/// The forms of which project are wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListForms {
    /// The project.
    pub project: ProjectId,
}

/// A form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Form {
    /// The form.
    pub id: FormId,
    /// Its name inside the team.
    pub name: String,
    /// Where it stands.
    pub state: FormState,
    /// The version the public sees or saw last. Left out for one that never opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    /// The address of its page. Left out for one that never opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Its languages, the first one first.
    pub languages: Vec<Language>,
    /// Whether it asks for an e-mail address. Then an answer can bring a person.
    pub asks_for_an_address: bool,
    /// The audiences people can join with it.
    pub audiences: Vec<AudienceId>,
    /// Its fields with choices, for whoever wants only the answers with one of them.
    pub choices: Vec<ChoiceField>,
    /// After how many months an answer is deleted.
    pub keeps_months: u8,
}

/// A field with choices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChoiceField {
    /// The name of the field in its form.
    pub field: String,
    /// What it asks, in the first language of the form.
    pub label: String,
    /// The choices in their order.
    pub choices: Vec<ChoiceName>,
}

/// A choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChoiceName {
    /// Its name in the field.
    pub id: String,
    /// What stands beside it, in the first language of the form.
    pub label: String,
}

/// Where can people join this audience?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WhereToJoin {
    /// The project.
    pub project: ProjectId,
    /// The audience.
    pub audience: AudienceId,
}

/// An open form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenForm {
    /// The form.
    pub form: FormId,
    /// Its name inside the team.
    pub name: String,
    /// The address of its page.
    pub address: String,
}
