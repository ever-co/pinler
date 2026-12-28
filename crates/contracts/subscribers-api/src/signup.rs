// SPDX-License-Identifier: Apache-2.0
//! The service `subscribers.signup@1`.

use std::collections::BTreeMap;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::consent::Visit;
use crate::membership::AudienceId;

ever_pinler_core::id_type!(
    /// One text people agree to. It is never changed: another text has another id.
    ConsentTextId
);

/// How many characters the key of a sign-up has at most.
pub const SIGNUP_KEY_LENGTH: usize = 200;

/// Nobody can join this audience now.
#[must_use]
pub fn audience_closed() -> Problem {
    Problem::conflict("audience_closed", "This audience takes nobody new.")
}

/// The text somebody agreed to belongs to no audience, or to another one.
#[must_use]
pub fn unknown_consent_text() -> Problem {
    let error = FieldProblem {
        path: "evidence.agreed.text".to_owned(),
        message: "must be a text of this audience".to_owned(),
    };
    Problem::invalid("Check what this person agreed to.", vec![error])
}

/// The key stood for another sign-up before. It is a mistake of the caller, so no person reads it.
#[must_use]
pub fn signup_key_in_use(key: &str) -> CallError {
    CallError::permanent("key_in_use", format!("the key {key} had another content"))
}

/// The texts of which audience are wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskConsentTexts {
    /// The project.
    pub project: ProjectId,
    /// The audience.
    pub audience: AudienceId,
}

/// A text people agree to when they join. A person of the team read and approved it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConsentText {
    /// The text.
    pub id: ConsentTextId,
    /// Its language.
    pub language: Language,
    /// Its words, to be shown as they are.
    pub text: String,
}

/// How somebody said that they want the mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Agreed {
    /// With a tick beside the text.
    Tick {
        /// The text.
        text: ConsentTextId,
        /// Whether the tick was there when the page came.
        set_at_start: bool,
    },
    /// With the button of a form that is there for nothing else.
    Button {
        /// The text beside it, where one stood.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<ConsentTextId>,
    },
}

impl Agreed {
    /// The text they agreed to.
    #[must_use]
    pub const fn text(self) -> Option<ConsentTextId> {
        match self {
            Self::Tick { text, .. } => Some(text),
            Self::Button { text } => text,
        }
    }
}

/// What proves later that somebody wanted the mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignupEvidence {
    /// The record they agreed at, such as a form.
    pub record: RecordRef,
    /// Its version, whose words the module that owns it keeps.
    pub version: u32,
    /// How they agreed.
    pub agreed: Agreed,
    /// The country they came from, as two capital letters, when the server in front knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// The visit.
    #[serde(default)]
    pub visit: Visit,
    /// The marks of the link that led them there, by their name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub marks: BTreeMap<String, String>,
    /// The host of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub came_from: Option<String>,
}

/// Somebody wants to join an audience.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Join {
    /// Names this sign-up, for example `form:<answer>:<audience>`: 1 to [`SIGNUP_KEY_LENGTH`] characters, nothing about the
    /// person. It is kept for 30 days at least.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The audience.
    pub audience: AudienceId,
    /// Their address.
    pub address: Address,
    /// Their first name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    /// Their last name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    /// The language they read.
    pub language: Language,
    /// What proves it.
    pub evidence: SignupEvidence,
    /// When they said so.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// Who hands it over.
    pub actor: Actor,
}

/// Without the person, so that no log holds one.
impl std::fmt::Debug for Join {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Join")
            .field("key", &self.key)
            .field("project", &self.project)
            .field("audience", &self.audience)
            .finish_non_exhaustive()
    }
}

contract! {
    /// The one way into an audience for another module, such as a form.
    pub trait SubscriberSignup = "subscribers.signup" @ 1, Service {
        /// The approved texts of an audience, the newest of each language, by language. A language without one is not there.
        fn texts(AskConsentTexts) -> Result<Vec<ConsentText>, Problem> as "texts", resend Safe;
        /// Takes a sign-up. It says only that it was taken and never what came of it: whether the person was there already,
        /// has to confirm, or may not be written to is nothing a stranger with a form may learn. A refusal is about the
        /// audience or the text. The same key takes one sign-up.
        fn join(in transaction, Join) -> Result<(), Problem> as "join", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use serde_json::json;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn SubscriberSignup as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [("texts", Resend::Safe, false), ("join", Resend::Safe, true)];
        assert_eq!(marks, expected);
        let name = <dyn SubscriberSignup as Contract>::CONTRACT.to_string();
        assert_eq!(name, "subscribers.signup@1");
    }

    #[test]
    fn a_sign_up_shows_no_person_in_a_log() {
        let join = Join {
            key: "form:1:2".to_owned(),
            project: ProjectId(Uuid::nil()),
            audience: AudienceId(Uuid::nil()),
            address: Address::parse("ines@acme.example").expect("an address"),
            first_name: Some("Ines".to_owned()),
            last_name: Some("Vogel".to_owned()),
            language: Language::parse("de").expect("a language"),
            evidence: SignupEvidence {
                record: RecordRef::new(
                    ModuleId::from_static("forms"),
                    RecordKind::from_static("form"),
                    Uuid::nil(),
                ),
                version: 3,
                agreed: Agreed::Tick {
                    text: ConsentTextId(Uuid::nil()),
                    set_at_start: false,
                },
                country: Some("DE".to_owned()),
                visit: Visit {
                    ip: Some([192, 0, 2, 7].into()),
                    ..Visit::default()
                },
                marks: BTreeMap::new(),
                came_from: None,
            },
            at: OffsetDateTime::UNIX_EPOCH,
            actor: Actor::LocalOwner,
        };
        let shown = format!("{join:?}").to_lowercase();
        assert!(shown.contains("form:1:2"), "{shown}");
        for secret in ["ines", "vogel", "acme", "192.0"] {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
        let sent = serde_json::to_value(&join).expect("JSON");
        let agreed = json!({ "tick": { "text": Uuid::nil(), "set_at_start": false } });
        assert_eq!(sent["evidence"]["agreed"], agreed);
        assert_eq!(
            serde_json::from_value::<Join>(sent).expect("a sign-up"),
            join
        );
    }

    #[test]
    fn every_refusal_has_its_code_and_its_status() {
        let refusals = [
            (audience_closed(), 409, "audience_closed"),
            (unknown_consent_text(), 400, "validation_failed"),
        ];
        for (refusal, status, code) in refusals {
            assert_eq!((refusal.status, refusal.code.as_ref()), (status, code));
        }
        assert_eq!(signup_key_in_use("form:1:2").code, "key_in_use");
    }
}
