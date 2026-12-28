// SPDX-License-Identifier: Apache-2.0
//! The question right before a send: is this still wanted?

use ever_pinler_core::contract::ContractRef;
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::record::RecordRef;
use ever_pinler_inbox_api::SentMessageId;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How many messages one question is about at most.
pub const MAX_WANTED: usize = 500;

/// Somebody who knows whether a message is still wanted: `delivery.owner@1`.
///
/// An automation declares one, because a person can answer after their mail was queued. A message that names an owner goes out
/// only when that owner says yes at that moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MessageOwner {
    /// Its name, such as `automation.enrolments`. A [`NewMessage`](crate::NewMessage) names it.
    pub name: DeclName,
}

/// Messages that are about to go out, at most [`MAX_WANTED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskWanted {
    /// The messages.
    pub messages: Vec<OwnedMessage>,
}

/// One of them, by what its owner knows it by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnedMessage {
    /// The message.
    pub id: SentMessageId,
    /// Its key, which the owner chose.
    pub key: String,
    /// The project that writes.
    pub project: ProjectId,
    /// The record it belongs to.
    pub record: RecordRef,
    /// Who gets it. Nothing for a test to oneself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
}

/// What the owner says of a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StillWanted {
    /// It may go.
    Yes,
    /// Not now. It is not sent and waits. An owner that never wants it again stops it with
    /// [`stop`](crate::DeliverySend::stop).
    No {
        /// Why, one sentence for a person.
        why: String,
    },
}

impl Declaration for MessageOwner {
    const DECLARATION: ContractRef = ContractRef::from_static("delivery.owner", 1);
    type Asked = AskWanted;
    /// One for each message, in their order.
    type Answer = Vec<StillWanted>;

    fn name(&self) -> &DeclName {
        &self.name
    }
}

/// What came back for each of the messages that were asked about. Nothing is no answer, and no answer is never a yes: that is
/// so for an owner that is off, missing or late, and for one that leaves a message out, because then nobody knows which.
#[must_use]
pub fn each_wanted(
    asked: &AskWanted,
    answer: Option<Vec<StillWanted>>,
) -> Vec<Option<StillWanted>> {
    let count = asked.messages.len();
    match answer {
        Some(answers) if answers.len() == count => answers.into_iter().map(Some).collect(),
        _ => vec![None; count],
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use uuid::Uuid;

    use super::*;

    fn asked(count: usize) -> AskWanted {
        let (module, kind) = (
            ModuleId::from_static("automation"),
            RecordKind::from_static("enrolment"),
        );
        let message = OwnedMessage {
            id: SentMessageId(Uuid::nil()),
            key: "automation:step:1".to_owned(),
            project: ProjectId(Uuid::nil()),
            record: RecordRef::new(module, kind, Uuid::nil()),
            contact: None,
        };
        AskWanted {
            messages: vec![message; count],
        }
    }

    #[test]
    fn only_a_yes_for_each_message_is_a_yes() {
        let asked = asked(2);
        let no = StillWanted::No {
            why: "They answered.".to_owned(),
        };
        let both = Some(vec![StillWanted::Yes, no.clone()]);
        let read = each_wanted(&asked, both);
        assert_eq!(read, [Some(StillWanted::Yes), Some(no)]);
        for answer in [None, Some(Vec::new()), Some(vec![StillWanted::Yes; 3])] {
            assert_eq!(each_wanted(&asked, answer), [None, None]);
        }
    }

    #[test]
    fn an_owner_is_declared_under_the_name_of_the_contract() {
        assert_eq!(MessageOwner::DECLARATION.to_string(), "delivery.owner@1");
        let name = DeclName::from_static("automation.enrolments");
        assert_eq!(MessageOwner { name: name.clone() }.name(), &name);
    }
}
