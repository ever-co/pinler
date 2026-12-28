// SPDX-License-Identifier: Apache-2.0
//! The service `subscribers.audience@1`.

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::membership::{AudienceId, MembershipId};
use crate::proof::ConsentProof;

/// What people join an audience for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AudiencePurpose {
    /// News.
    Newsletter,
    /// A place in a queue.
    Waitlist,
    /// Somebody shows them the product.
    Demo,
    /// What changes in a product.
    Updates,
}

/// A list people join.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Audience {
    /// The audience.
    pub id: AudienceId,
    /// Its name.
    pub name: String,
    /// What people join it for.
    pub purpose: AudiencePurpose,
    /// Whether people can join it now.
    pub open: bool,
    /// How many get its mail.
    pub subscribed: u64,
}

/// The audiences of which project are wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListAudiences {
    /// The project.
    pub project: ProjectId,
}

/// The next people of an audience.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskRecipients {
    /// The project.
    pub project: ProjectId,
    /// The audience.
    pub audience: AudienceId,
    /// Where the page before ended. Left out: from the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<MembershipId>,
    /// How many: 1 to [`MAX_PEOPLE`](crate::MAX_PEOPLE).
    pub limit: u16,
}

/// Some people of an audience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecipientPage {
    /// The proof of each, in the order they joined.
    pub proofs: Vec<ConsentProof>,
    /// Where the next page begins. Nothing after the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<MembershipId>,
}

contract! {
    /// The audiences of a project, and everybody who gets their mail.
    pub trait SubscriberAudiences = "subscribers.audience" @ 1, Service {
        /// The audiences of a project by name, those nobody can join any more too.
        fn list(ListAudiences) -> Vec<Audience> as "list", resend Safe;
        /// Everybody who is subscribed, page by page. Nobody comes twice, and whoever joins meanwhile comes at the end.
        fn recipients(AskRecipients) -> Result<RecipientPage, Problem> as "recipients", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn SubscriberAudiences as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("list", Resend::Safe, false),
            ("recipients", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn SubscriberAudiences as Contract>::CONTRACT.to_string();
        assert_eq!(name, "subscribers.audience@1");
    }
}
