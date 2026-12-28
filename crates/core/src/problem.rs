// SPDX-License-Identifier: Apache-2.0
//! The one shape of a refusal: a stable code for programs, and the sentence a person reads.

use std::borrow::Cow;
use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What is wrong with one member of a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FieldProblem {
    /// Where it is, as the path of member names joined by dots.
    pub path: String,
    /// What is wrong, in words for a person.
    pub message: String,
}

/// What keeps a part that is on from working.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MissingSetup {
    /// What is missing, a stable word such as `sender`.
    pub missing: String,
    /// The address of the page where it is added, such as `/delivery/senders`.
    pub add_at: String,
    /// What works without it, in a sentence.
    pub works_without: String,
}

/// A refusal or a failure, as every operation answers it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, thiserror::Error)]
#[error("{code}: {message}")]
pub struct Problem {
    /// The HTTP status.
    pub status: u16,
    /// A stable word for programs, for example `module_off`.
    pub code: Cow<'static, str>,
    /// The sentence a person reads.
    pub message: String,
    /// What is wrong with the members of the request, when that is the reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<FieldProblem>,
    /// More members of this one code, for example how long to wait.
    #[serde(flatten)]
    pub more: BTreeMap<String, Value>,
}

impl Problem {
    /// A problem with a status, a code and a sentence.
    #[must_use]
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code: Cow::Borrowed(code),
            message: message.into(),
            errors: Vec::new(),
            more: BTreeMap::new(),
        }
    }

    /// 400: the request cannot be understood.
    #[must_use]
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(400, "bad_request", message)
    }

    /// 400: members of the request break their rules.
    #[must_use]
    pub fn invalid(message: impl Into<String>, errors: Vec<FieldProblem>) -> Self {
        Self {
            errors,
            ..Self::new(400, "validation_failed", message)
        }
    }

    /// 401: no credential, or a wrong one.
    #[must_use]
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(401, "credential_required", message)
    }

    /// 403 with the code of the reason.
    #[must_use]
    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(403, code, message)
    }

    /// 404: the record does not exist, or not for this workspace.
    #[must_use]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(404, "not_found", message)
    }

    /// 409: the state of the record does not allow it.
    #[must_use]
    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(409, code, message)
    }

    /// 409: the part is on and cannot work yet, because something was never set up. The sentence says what is missing
    /// and where to add it; the members say the same to a program.
    #[must_use]
    pub fn not_set_up(message: impl Into<String>, setup: &MissingSetup) -> Self {
        Self::conflict("not_set_up", message)
            .with("missing", setup.missing.as_str())
            .with("where", setup.add_at.as_str())
            .with("worksWithout", setup.works_without.as_str())
    }

    /// 503: something this needs is not there right now.
    #[must_use]
    pub fn unavailable(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(503, code, message)
    }

    /// 500: a failure of ours. What happened goes into the log, never into the answer.
    #[must_use]
    pub fn internal() -> Self {
        Self::new(
            500,
            "internal",
            "Something went wrong on our side. Try again in a moment.",
        )
    }

    /// Adds a member.
    #[must_use]
    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.more.insert(name.to_owned(), value.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_carries_the_sentence_and_its_members() {
        let problem = Problem::forbidden("module_off", "This module is switched off.")
            .with("module", "submissions");
        let json = serde_json::to_value(&problem).expect("a problem");
        assert_eq!(
            json,
            serde_json::json!({
                "status": 403,
                "code": "module_off",
                "message": "This module is switched off.",
                "module": "submissions",
            })
        );
        let back: Problem = serde_json::from_value(json).expect("the same problem");
        assert_eq!(back, problem);
    }

    #[test]
    fn a_part_that_was_never_set_up_says_what_is_missing_and_where_to_add_it() {
        let sentence = "E-mails cannot go out yet: no sender is ready. Add one under Delivery.";
        let setup = MissingSetup {
            missing: "sender".to_owned(),
            add_at: "/delivery/senders".to_owned(),
            works_without: "You can write and approve e-mails.".to_owned(),
        };
        let problem = Problem::not_set_up(sentence, &setup);
        let expected = serde_json::json!({
            "status": 409,
            "code": "not_set_up",
            "message": sentence,
            "missing": "sender",
            "where": "/delivery/senders",
            "worksWithout": "You can write and approve e-mails.",
        });
        assert_eq!(serde_json::to_value(&problem).expect("a problem"), expected);
    }
}
