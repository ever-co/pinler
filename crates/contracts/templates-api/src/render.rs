// SPDX-License-Identifier: Apache-2.0
//! The service `templates.render@1`.

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::contract;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::Wrong;
use crate::filling::Filling;
use crate::finished::FinishedMessage;
use crate::missing::MissingField;
use crate::version::{TemplateId, Version, VersionId};

/// How many people one call makes messages for.
pub const MAX_FILLINGS: usize = 100;

/// How many versions one call reads.
pub const MAX_READ: usize = 50;

/// Which version is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Which {
    /// This one, in its own language.
    Version(VersionId),
    /// The approved one of a template, in the language of each person.
    Approved(TemplateId),
}

/// Messages that are wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Render {
    /// The project.
    pub project: ProjectId,
    /// Which version.
    pub which: Which,
    /// What the messages are sent for. The kind of the template has to be for the same.
    pub purpose: PurposeKind,
    /// Whether this is a test that somebody sends to themselves. Only then may the version lack its yes.
    #[serde(default)]
    pub test_to_myself: bool,
    /// The people: 1 to [`MAX_FILLINGS`].
    pub fillings: Vec<Filling>,
}

impl Render {
    /// Whether it can be asked like this, or the refusal with each wrong place.
    pub fn check(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::default();
        if !(1..=MAX_FILLINGS).contains(&self.fillings.len()) {
            let sentence = format!("must be 1 to {MAX_FILLINGS} people");
            wrong.add("fillings", sentence);
        }
        for (index, filling) in self.fillings.iter().enumerate() {
            filling.check(&format!("fillings.{}", index + 1), &mut wrong);
        }
        wrong.finish()
    }
}

/// What became of one filling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rendered {
    /// Who it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// The version that was used.
    pub version: VersionId,
    /// Its language, where it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// The message, or what it lacks.
    pub result: RenderedAs,
}

/// A message, or why this person gets none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RenderedAs {
    /// The message.
    Message(Box<FinishedMessage>),
    /// This person gets none: these fields have no words to show, and the text says nothing else for them, or they keep the
    /// subject empty. The others get theirs. [`fields_missing`](crate::fields_missing) says it in a sentence.
    Missing(Vec<MissingField>),
    /// This person gets none: with their values the text is longer than a message may be. The others get theirs.
    /// [`message_too_long`](crate::message_too_long) says it, with a code.
    TooLong,
}

/// Versions somebody asks about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadVersions {
    /// The project.
    pub project: ProjectId,
    /// The versions, at most [`MAX_READ`].
    pub versions: Vec<VersionId>,
}

contract! {
    /// Finished messages from saved texts.
    pub trait TemplateRender = "templates.render" @ 1, Service {
        /// The message of each filling, in their order. The same question gives the same bytes. A version without a yes is
        /// refused, but for a test to oneself, and so is one that was written for another purpose.
        fn render(Render) -> Result<Vec<Rendered>, Problem> as "render", resend Safe;
        /// What is known of these versions. One the project does not have is left out.
        fn versions(ReadVersions) -> Vec<Version> as "versions", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use uuid::Uuid;

    use super::*;
    use crate::field::{FieldName, WAY_OUT};
    use crate::filling::{FieldValue, GivenLink, MAX_VALUES, VALUE_LENGTH};

    fn asked(fillings: Vec<Filling>) -> Render {
        Render {
            project: ProjectId(Uuid::nil()),
            which: Which::Version(VersionId(Uuid::nil())),
            purpose: PurposeKind::Service,
            test_to_myself: false,
            fillings,
        }
    }

    fn wrong(fillings: Vec<Filling>) -> Vec<String> {
        let problem = asked(fillings).check().expect_err("refused");
        problem.errors.into_iter().map(|one| one.path).collect()
    }

    fn field(name: &str) -> FieldName {
        FieldName::parse(name).expect("a field")
    }

    #[test]
    fn a_call_makes_1_to_100_messages() {
        assert_eq!(
            asked(vec![Filling::default(); MAX_FILLINGS]).check(),
            Ok(())
        );
        assert_eq!(wrong(Vec::new()), ["fillings"]);
        assert_eq!(
            wrong(vec![Filling::default(); MAX_FILLINGS + 1]),
            ["fillings"]
        );
    }

    #[test]
    fn a_filling_has_its_limits_and_no_way_out() {
        let text = |length| FieldValue::Text("a".repeat(length));
        let with_values = |count: usize, length| Filling {
            values: (0..count)
                .map(|one| (field(&format!("contact.f{one}")), text(length)))
                .collect(),
            ..Filling::default()
        };
        assert_eq!(asked(vec![with_values(MAX_VALUES, 1)]).check(), Ok(()));
        assert_eq!(wrong(vec![with_values(MAX_VALUES + 1, 1)]), ["fillings.1"]);
        assert_eq!(asked(vec![with_values(1, VALUE_LENGTH)]).check(), Ok(()));
        let long = wrong(vec![Filling::default(), with_values(1, VALUE_LENGTH + 1)]);
        assert_eq!(long, ["fillings.2.values.contact.f0"]);
        let with_link = |name: &str, address: &str| {
            let address = address.to_owned();
            let link = GivenLink {
                address,
                lets_in: true,
            };
            Filling {
                links: [(field(name), link)].into(),
                ..Filling::default()
            }
        };
        let confirm = "https://example.com/confirm/x";
        assert_eq!(
            asked(vec![with_link("links.confirm", confirm)]).check(),
            Ok(())
        );
        for (name, address) in [("links.confirm", "http://example.com"), (WAY_OUT, confirm)] {
            let path = format!("fillings.1.links.{name}");
            assert_eq!(wrong(vec![with_link(name, address)]), [path]);
        }
    }

    #[test]
    fn a_value_is_words_or_a_yes() {
        let read = |json: &str| serde_json::from_str::<FieldValue>(json).ok();
        assert_eq!(read("true"), Some(FieldValue::YesNo(true)));
        assert_eq!(read("\"true\""), Some(FieldValue::Text("true".to_owned())));
        assert_eq!(read("3"), None);
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn TemplateRender as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("render", Resend::Safe, false),
            ("versions", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn TemplateRender as Contract>::CONTRACT.to_string();
        assert_eq!(name, "templates.render@1");
    }
}
