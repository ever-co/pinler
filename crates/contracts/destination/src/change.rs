// SPDX-License-Identifier: Apache-2.0
//! The prepared change: what a person approves, and what is sent. Its hash is made from its canonical JSON, so the
//! member names and which members are left out are part of the contract.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::playbook::{Automation, Method};

/// Why an entry cannot be approved as it is.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum ProblemCode {
    /// The destination takes nothing now.
    Closed,
    /// It does not list this kind of product.
    NotAccepted,
    /// The product does not meet a floor.
    Ineligible,
    /// The product is there already.
    Duplicate,
    /// A section must be chosen.
    SectionRequired,
    /// The entry is too long.
    EntryTooLong,
    /// The profile lacks a field.
    MissingField,
    /// The list file could not be read.
    FileUnavailable,
    /// The path of the entry's file cannot be taken.
    InvalidPath,
    /// The entry cannot be taken as it is.
    InvalidEntry,
}

impl ProblemCode {
    /// Every code, in the order of the old list.
    pub const ALL: [Self; 10] = [
        Self::Closed,
        Self::NotAccepted,
        Self::Ineligible,
        Self::Duplicate,
        Self::SectionRequired,
        Self::EntryTooLong,
        Self::MissingField,
        Self::FileUnavailable,
        Self::InvalidPath,
        Self::InvalidEntry,
    ];
}

/// One problem of an entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct EntryProblem {
    /// Its code.
    pub code: ProblemCode,
    /// What a person reads.
    pub message: String,
}

impl EntryProblem {
    /// A problem.
    #[must_use]
    pub fn new(code: ProblemCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// A file as GitHub gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TargetFile {
    /// The branch it was read from.
    pub branch: String,
    /// The commit.
    pub sha: String,
    /// Its text.
    pub content: String,
}

/// The branch and commit a change was made against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Base {
    /// The branch.
    pub branch: String,
    /// The commit.
    pub sha: String,
}

/// The text of a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestText {
    /// Its title.
    pub title: String,
    /// Its body.
    pub body: String,
}

/// The text of an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueText {
    /// `owner/name` on GitHub.
    pub repository: String,
    /// Its title.
    pub title: String,
    /// Its body.
    pub body: String,
    /// The issue form, a path, or nothing.
    pub form: Option<String>,
}

/// A form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FormAddress {
    /// The page of the form.
    pub url: String,
    /// The fields whose length the site publishes, each with the words for it. Left out when the site publishes none,
    /// so earlier drafts keep their hash.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FormText>,
}

/// A field of a form with the words a person pastes into it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FormText {
    /// Which field: `name`, `tagline`, `short`, `description`, `feature`, `story`, `priceText` or `message`.
    pub name: String,
    /// The words for it, or nothing when the person writes them on the form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The fewest characters the site takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    /// The most characters the site takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
}

/// The registry an entry is published to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RegistryEntry {
    /// Always `mcp-registry`.
    pub api: String,
    /// The name of the server there.
    pub name: String,
}

/// The routes for an agent, on an entry for a destination that offers them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentEntry {
    /// The routes, as the playbook names them: `rest`, `mcp` or `skill`, with their pages.
    pub routes: Vec<AgentRouteEntry>,
}

/// One route for an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRouteEntry {
    /// `rest`, `mcp` or `skill`.
    pub kind: String,
    /// The page that describes it.
    pub docs: String,
    /// The endpoint, or nothing.
    pub url: Option<String>,
    /// The route makes a draft the person confirms on the site.
    pub draft_only: bool,
}

/// What a person approves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PreparedChange {
    /// The destination.
    pub destination_id: String,
    /// The revision of its playbook.
    pub destination_revision: u32,
    /// How it takes entries.
    pub method: Method,
    /// How much of sending Pinler may do, a stale playbook counted.
    pub automation: Automation,
    /// The repository of the target, or nothing.
    pub repository: Option<String>,
    /// The branch and commit of the list as it was read.
    pub base: Option<Base>,
    /// The branch of the pull request.
    pub branch: Option<String>,
    /// The file it changes.
    pub file: Option<String>,
    /// The line, the description or the summary.
    pub entry: Option<String>,
    /// The number of the new line.
    pub line: Option<u32>,
    /// The line before it.
    pub before: Option<String>,
    /// The line after it.
    pub after: Option<String>,
    /// The section it goes in.
    pub section: Option<String>,
    /// The content of the entry's own file, or of `server.json`.
    pub content: Option<String>,
    /// The text of the pull request.
    pub pull_request: Option<PullRequestText>,
    /// The text of the issue.
    pub issue: Option<IssueText>,
    /// The form.
    pub form: Option<FormAddress>,
    /// What the person checks before sending.
    pub checklist: Vec<String>,
    /// The summary written for this destination alone. Left out when the profile's is used, so earlier drafts keep their
    /// hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The description written for this destination's form alone. Left out when the profile's is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Only on an entry for a registry with its own publishing route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<RegistryEntry>,
    /// Only on an entry for a destination with routes for agents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentEntry>,
}

/// A line of a list that carries the product already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Duplicate {
    /// Its number, from 1.
    pub line: u32,
    /// Its text.
    pub text: String,
}

/// A section of a list that holds entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Section {
    /// Its heading.
    pub heading: String,
    /// The level of the heading.
    pub level: u32,
    /// The line of the heading, from 1.
    pub line: u32,
    /// How many entries it holds.
    pub items: u32,
}

/// The file as the pull request writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileWrite {
    /// The path.
    pub path: String,
    /// The content.
    pub content: String,
}

/// A prepared entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Prepared {
    /// What a person approves.
    pub change: PreparedChange,
    /// What speaks against it.
    pub problems: Vec<EntryProblem>,
    /// The lines that carry the product already.
    pub duplicates: Vec<Duplicate>,
    /// The sections of the list.
    pub sections: Vec<Section>,
    /// The hash of the change.
    pub hash: String,
    /// The file as the pull request writes it. It follows from the change, so the hash leaves it out.
    pub write: Option<FileWrite>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn change() -> PreparedChange {
        PreparedChange {
            destination_id: "directory:example".to_owned(),
            destination_revision: 2,
            method: Method::WebForm,
            automation: Automation::Prepared,
            repository: None,
            base: None,
            branch: None,
            file: None,
            entry: None,
            line: None,
            before: None,
            after: None,
            section: None,
            content: None,
            pull_request: None,
            issue: None,
            form: Some(FormAddress {
                url: "https://directory.example.com/submit".to_owned(),
                fields: Vec::new(),
            }),
            checklist: Vec::new(),
            summary: None,
            description: None,
            registry: None,
            agent: None,
        }
    }

    #[test]
    fn members_added_later_are_left_out_when_unused_so_old_hashes_stay() {
        let written = serde_json::to_value(change()).expect("JSON");
        let members: Vec<&String> = written.as_object().expect("an object").keys().collect();
        assert_eq!(members.len(), 18);
        assert_eq!(
            written["form"],
            json!({ "url": "https://directory.example.com/submit" })
        );
        assert_eq!(written["pullRequest"], json!(null));
        let mut with_summary = change();
        with_summary.summary = Some("Own words.".to_owned());
        let written = serde_json::to_value(with_summary).expect("JSON");
        assert_eq!(written["summary"], "Own words.");
    }

    #[test]
    fn the_fields_of_a_form_carry_only_what_the_site_publishes() {
        let mut with_fields = change();
        with_fields.description = Some("A longer story, for this directory.".to_owned());
        if let Some(form) = with_fields.form.as_mut() {
            form.fields = vec![
                FormText {
                    name: "tagline".to_owned(),
                    text: Some("Menus as JSON.".to_owned()),
                    min: None,
                    max: Some(140),
                },
                FormText {
                    name: "story".to_owned(),
                    text: None,
                    min: Some(50),
                    max: None,
                },
            ];
        }
        let written = serde_json::to_value(&with_fields).expect("JSON");
        assert_eq!(
            written["form"]["fields"],
            json!([
                { "name": "tagline", "text": "Menus as JSON.", "max": 140 },
                { "name": "story", "min": 50 },
            ])
        );
        assert_eq!(
            written["description"],
            "A longer story, for this directory."
        );
        let read: PreparedChange = serde_json::from_value(written).expect("a change");
        assert_eq!(read, with_fields);
    }

    #[test]
    fn problem_codes_keep_their_words() {
        let problem = EntryProblem::new(ProblemCode::SectionRequired, "Choose a section.");
        let written = serde_json::to_value(problem).expect("JSON");
        assert_eq!(
            written,
            json!({ "code": "section-required", "message": "Choose a section." })
        );
    }
}
