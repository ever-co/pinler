// SPDX-License-Identifier: Apache-2.0
//! The service `templates.library@1`.

use ever_pinler_approvals_api::{Approver, Covers, Fingerprint};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::Wrong;
use crate::kind::TemplateKind;
use crate::look::OwnBrand;
use crate::text::Written;
use crate::version::{SavedVersion, Version, VersionId};

/// How many versions [`TemplateLibrary::list`] answers at most.
pub const MAX_LISTED: usize = 100;

/// The longest key of a save, in characters.
pub const KEY_LENGTH: usize = 200;

/// A text that is saved as a version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SaveTemplate {
    /// Names this save. The same key gives the same version again.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The record the text belongs to. It has one template of each kind.
    pub owner: RecordRef,
    /// What it is for.
    pub kind: TemplateKind,
    /// Its language. Left out: the one language the template has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// The words.
    pub written: Written,
    /// What the owner has of its own in how it looks. Everything else comes from the brand kit of the project.
    #[serde(default)]
    pub brand: OwnBrand,
    /// Who saves it.
    pub actor: Actor,
}

impl SaveTemplate {
    /// Whether it can be saved as far as this contract knows, or the refusal with each wrong place. The module also reads
    /// Markdown and knows which fields there are.
    pub fn check(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::default();
        if self.key.trim().is_empty() {
            wrong.add("key", "must not be empty");
        }
        wrong.length("key", &self.key, KEY_LENGTH);
        self.written.note(&mut wrong);
        self.brand.check(&mut wrong);
        wrong.finish()
    }
}

/// Which versions of a record are wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListVersions {
    /// The project.
    pub project: ProjectId,
    /// The record the texts belong to.
    pub owner: RecordRef,
    /// Only this kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TemplateKind>,
}

/// A yes to a version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApproveVersion {
    /// The project.
    pub project: ProjectId,
    /// The version.
    pub version: VersionId,
    /// The fingerprint of `covers`, as the page showed it to whoever says yes.
    pub read: Fingerprint,
    /// Everything the yes stands for. The mark of the version is one of its texts. The page of an e-mail names the people
    /// and the sender as well, so that one press is a yes to both.
    pub covers: Covers,
    /// Who says yes.
    pub by: Approver,
}

contract! {
    /// Texts that a module keeps here and shows on its own page.
    pub trait TemplateLibrary = "templates.library" @ 1, Service {
        /// Saves a text as a new version nobody said yes to. A text that equals the newest version of its language gives
        /// that version, and so does the same key. A saved version never changes.
        fn save(in transaction, SaveTemplate) -> Result<SavedVersion, Problem> as "save", resend Safe;
        /// The versions of a record, newest first: at most [`MAX_LISTED`].
        fn list(ListVersions) -> Vec<SavedVersion> as "list", resend Safe;
        /// Notes the yes of a person to a version. It is refused when the version says something else than the page they
        /// read. The same yes again changes nothing.
        fn approve(in transaction, ApproveVersion) -> Result<Version, Problem> as "approve", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use uuid::Uuid;

    use super::*;

    fn in_markdown(body: &str) -> SaveTemplate {
        let module = ModuleId::from_static("subscribers");
        SaveTemplate {
            key: "seed-1".to_owned(),
            project: ProjectId(Uuid::nil()),
            owner: RecordRef::new(module, RecordKind::from_static("audience"), Uuid::nil()),
            kind: TemplateKind::Confirmation,
            language: None,
            written: Written::Markdown {
                subject: "Please confirm: {{ audience.name }}".to_owned(),
                preview: String::new(),
                body: body.to_owned(),
            },
            brand: OwnBrand::default(),
            actor: Actor::LocalOwner,
        }
    }

    fn paths(save: &SaveTemplate) -> Vec<String> {
        let problem = save.check().expect_err("refused");
        problem.errors.into_iter().map(|one| one.path).collect()
    }

    #[test]
    fn markdown_is_measured_before_it_is_read() {
        use crate::text::{MARKDOWN_LENGTH, MARKDOWN_LINE_LENGTH};
        assert_eq!(in_markdown(&"a".repeat(MARKDOWN_LENGTH)).check(), Ok(()));
        assert_eq!(
            paths(&in_markdown(&"a".repeat(MARKDOWN_LENGTH + 1))),
            ["body"]
        );
        assert_eq!(paths(&in_markdown(" \n")), ["body"]);
        let mut save = in_markdown("Hi");
        save.written = Written::Markdown {
            subject: "a".repeat(MARKDOWN_LINE_LENGTH),
            preview: "a".repeat(MARKDOWN_LINE_LENGTH + 1),
            body: "Hi".to_owned(),
        };
        assert_eq!(paths(&save), ["preview"]);
        let mut save = in_markdown("Hi");
        save.key = String::new();
        save.brand.name = Some("Acme\nBcc: x".to_owned());
        assert_eq!(paths(&save), ["key", "brand.name"]);
        save.key = "a".repeat(KEY_LENGTH + 1);
        save.brand.name = Some("Acme".to_owned());
        assert_eq!(paths(&save), ["key"]);
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn TemplateLibrary as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("save", Resend::Safe, true),
            ("list", Resend::Safe, false),
            ("approve", Resend::Safe, true),
        ];
        assert_eq!(marks, expected);
        let name = <dyn TemplateLibrary as Contract>::CONTRACT.to_string();
        assert_eq!(name, "templates.library@1");
    }
}
