// SPDX-License-Identifier: Apache-2.0
//! The service `subscribers.consent@1`.

use std::net::IpAddr;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::membership::{AudienceId, Membership, MembershipId};
use crate::proof::{ConsentProof, NoConsent};

/// How many people one call names at most.
pub const MAX_PEOPLE: usize = 500;

/// There is no such audience in this project.
#[must_use]
pub fn audience_not_found() -> Problem {
    Problem::not_found("Audience was not found.")
}

/// There is no such membership.
#[must_use]
pub fn membership_not_found() -> Problem {
    Problem::not_found("Subscription was not found.")
}

/// Refuses a call that names more than [`MAX_PEOPLE`]. It is a mistake of the caller, so no person reads it. Whoever fills
/// one of the services asks this first.
pub fn at_most_500(count: usize) -> Answer<()> {
    if count <= MAX_PEOPLE {
        return Ok(());
    }
    let log = format!("{count} people in one call, at most {MAX_PEOPLE} are answered");
    Err(CallError::permanent("too_many", log))
}

/// People somebody would like to write to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskProofs {
    /// The project.
    pub project: ProjectId,
    /// The audience.
    pub audience: AudienceId,
    /// The people, at most [`MAX_PEOPLE`].
    pub contacts: Vec<ContactId>,
}

/// What is known of the consent of one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProofFor {
    /// The person, by the id that was asked for.
    pub contact: ContactId,
    /// Whether they may get the mail.
    pub answer: MayGet,
}

/// Whether somebody may get the mail of an audience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MayGet {
    /// They agreed. This is the proof.
    Yes(ConsentProof),
    /// They get none.
    No(NoConsent),
}

/// Proofs somebody holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StillHold {
    /// The proofs, at most [`MAX_PEOPLE`].
    pub proofs: Vec<ConsentProof>,
}

/// How somebody said that they want no more mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WithdrawnHow {
    /// On the page a link in a mail opens.
    Link,
    /// With the button of their mail program.
    MailProgram,
    /// In a reply.
    Reply,
    /// Somebody of the team did it for them.
    ByHand,
}

/// The visit in which somebody left, for the record of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Visit {
    /// The address they came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip: Option<IpAddr>,
    /// The program they used, as it names itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// The page they were on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// Somebody wants no more mail of an audience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Withdraw {
    /// Their membership.
    pub membership: MembershipId,
    /// When they said so. A word from before they joined changes nothing: the newer one counts.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// How.
    pub how: WithdrawnHow,
    /// The visit, where there was one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visit: Option<Visit>,
    /// Why, in their own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Who notes it.
    pub actor: Actor,
}

contract! {
    /// Who may get the mail of an audience.
    pub trait SubscriberConsent = "subscribers.consent" @ 1, Service {
        /// For each of these people, in their order, a proof that they agreed or the reason why there is none.
        fn proofs(AskProofs) -> Result<Vec<ProofFor>, Problem> as "proofs", resend Safe;
        /// For each of these proofs, in their order, nothing while it holds, or the reason why it does no more. A proof that
        /// nobody issued holds for nobody. `delivery` asks this right before a send.
        fn still_holds(StillHold) -> Vec<Option<NoConsent>> as "still-holds", resend Safe;
        /// Notes that somebody wants no more mail of an audience, and answers their membership as it is now. Somebody who
        /// left already stays as they are, and whoever marked a mail as spam stays so.
        fn withdraw(in transaction, Withdraw) -> Result<Membership, Problem> as "withdraw", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn SubscriberConsent as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("proofs", Resend::Safe, false),
            ("still-holds", Resend::Safe, false),
            ("withdraw", Resend::Safe, true),
        ];
        assert_eq!(marks, expected);
        let name = <dyn SubscriberConsent as Contract>::CONTRACT.to_string();
        assert_eq!(name, "subscribers.consent@1");
    }

    #[test]
    fn a_call_names_500_people_and_no_more() {
        assert!(at_most_500(MAX_PEOPLE).is_ok());
        assert!(at_most_500(MAX_PEOPLE + 1).is_err());
        assert_eq!(audience_not_found().message, "Audience was not found.");
        assert_eq!(membership_not_found().status, 404);
    }
}
