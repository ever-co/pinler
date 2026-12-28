// SPDX-License-Identifier: Apache-2.0
//! The service `automation.enrol@1`: who is in an automation.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::Answer;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::step::check_key;

ever_pinler_core::id_type!(
    /// An automation of a project.
    AutomationId
);

ever_pinler_core::id_type!(
    /// The stay of one person in an automation. Somebody who comes in once more has another one.
    EnrolmentId
);

/// Somebody who is to come into an automation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Enrol {
    /// What the caller names this, 1 to [`KEY_LENGTH`](crate::KEY_LENGTH) characters. The same key is the same stay.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The automation.
    pub automation: AutomationId,
    /// The person.
    pub contact: ContactId,
    /// Who lets them in.
    pub actor: Actor,
}

impl Enrol {
    /// Refuses a key that is empty or too long. Whoever implements [`AutomationEnrol`] asks this first.
    pub fn check(&self) -> Answer<()> {
        check_key(&self.key)
    }
}

/// Where somebody stands who was to come in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Stands {
    /// They came in. What asks the other parts, such as "only if", is asked at their first turn, so the stay can end right there.
    In(EnrolmentId),
    /// They wait for a place, because as many came in today as may.
    InLine(EnrolmentId),
    /// They are inside already, or in line, and stay where they are.
    InsideAlready(EnrolmentId),
    /// They do not come in.
    NotIn {
        /// A stable word for programs, such as `in-before`.
        code: String,
        /// What a person reads.
        why: String,
    },
}

/// Somebody who is to leave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Leave {
    /// The project.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
    /// What they leave.
    pub from: LeaveFrom,
    /// Why.
    pub reason: LeaveReason,
    /// Who takes them out.
    pub actor: Actor,
}

/// What somebody leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LeaveFrom {
    /// This automation.
    Automation(AutomationId),
    /// Every automation of the project that writes to this audience. Whoever left one audience still wants what comes to the
    /// others, so the others go on.
    Audience(AudienceId),
    /// Every automation of the project, such as after "no more mail", a complaint, or an answer.
    Everything,
}

/// Why somebody leaves before the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LeaveReason {
    /// They answered.
    Answered,
    /// They left an audience, or want no more mail at all. [`Leave::from`] says which: with
    /// [`Audience`](LeaveFrom::Audience) only what writes to that audience ends.
    Unsubscribed,
    /// Their address takes no mail.
    Bounced,
    /// They marked a mail as spam.
    Complained,
    /// They were erased.
    Erased,
    /// They reached the goal.
    Goal,
    /// Somebody took them out.
    ByHand,
    /// They were removed from the project.
    Removed,
}

impl LeaveReason {
    /// Every reason.
    pub const ALL: [Self; 8] = [
        Self::Answered,
        Self::Unsubscribed,
        Self::Bounced,
        Self::Complained,
        Self::Erased,
        Self::Goal,
        Self::ByHand,
        Self::Removed,
    ];

    /// Whether the person did this, whichever id it came with: they answered, want no more mail, complained or reached the goal.
    /// The other reasons are about one id, such as an address that takes no mail.
    #[must_use]
    pub const fn counts_for_every_id(self) -> bool {
        match self {
            Self::Answered | Self::Unsubscribed | Self::Complained | Self::Goal => true,
            Self::Bounced | Self::Erased | Self::ByHand | Self::Removed => false,
        }
    }

    /// The word for programs, as [`EnrolmentLeft::code`](crate::EnrolmentLeft::code) tells it to the others.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Answered => "answered",
            Self::Unsubscribed => "unsubscribed",
            Self::Bounced => "bounced",
            Self::Complained => "complained",
            Self::Erased => "erased",
            Self::Goal => "goal",
            Self::ByHand => "by-hand",
            Self::Removed => "removed",
        }
    }
}

/// The code of a stay that ended because its person turned out to be somebody who has another one. The module ends it by itself
/// when it hears of the merge, so it is no [`LeaveReason`].
///
/// What happened to either id happened to the person, in an automation and in a [series](crate::AutomationSeries):
/// - When one stay is over, the other one ends too: its person reached the end, or left for a reason that
///   [counts for every id](LeaveReason::counts_for_every_id). Where people may come in again, a stay that was over before the
///   other one began ends nothing.
/// - Of two that are open one goes on: the one whose mail the mail service has, else the one that is further, else the longer
///   one. What was queued for the other one is taken back.
/// - What a step sent to either id counts as sent, so the one that goes on leaves that step out.
/// - The [hours between two mails](crate::HOURS_BETWEEN_MAILS) count from the later mail of both.
pub const MERGED: &str = "merged";

/// What came of [`Leave`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Left {
    /// How many stays ended. None when they were in no automation, and that is fine.
    pub ended: u32,
    /// How many mails of these stays were queued and will not go out any more.
    pub taken_back: u32,
    /// How many mails of these stays the mail service has already, though nobody heard yet what became of them. They can
    /// still arrive, so none of them counts as taken back.
    pub handed_over: u32,
}

contract! {
    /// Lets a person into an automation, and takes them out.
    ///
    /// Both work in the transaction of the caller. Whoever leaves gets nothing any more: a mail that waits is taken back in the
    /// same transaction. One that was handed over to the mail service cannot be, and [`Left`] says so.
    ///
    /// The others are told in that transaction too, once for each stay: [`EnrolmentStarted`](crate::EnrolmentStarted) and
    /// [`EnrolmentLeft`](crate::EnrolmentLeft). When it is undone, nobody hears anything. Two calls at once for one person make
    /// one stay, and end it once: the second waits for the first and finds what it left.
    ///
    /// Two ids of one person are one person here, so after a merge both find the same stay, and each mail goes out once.
    /// [`MERGED`] says what becomes of two stays.
    pub trait AutomationEnrol = "automation.enrol" @ 1, Service {
        /// Lets somebody in, and says where they stand.
        ///
        /// Refused with [`automation_not_found`](crate::automation_not_found), with [`not_running`](crate::not_running), and
        /// with [`person_not_found`](ever_pinler_people_api::person_not_found) for somebody the project does not know. A key
        /// that let somebody else in is a mistake: [`key_in_use`](crate::key_in_use).
        fn enrol(in transaction, Enrol) -> Result<Stands, Problem> as "enrol", resend Safe;

        /// Takes somebody out of one automation, out of those that write to an audience, or out of all of the project.
        ///
        /// Refused with [`automation_not_found`](crate::automation_not_found) when it names one that is not there.
        fn leave(in transaction, Leave) -> Result<Left, Problem> as "leave", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::KEY_LENGTH;

    #[test]
    fn the_service_has_two_methods_in_the_transaction_of_the_caller() {
        let operations = <dyn AutomationEnrol as Contract>::operations();
        let told: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [("enrol", Resend::Safe, true), ("leave", Resend::Safe, true)];
        assert_eq!(told, expected);
    }

    #[test]
    fn a_key_has_its_length() {
        let with_key = |length| Enrol {
            key: "k".repeat(length),
            project: ProjectId(Uuid::nil()),
            automation: AutomationId(Uuid::nil()),
            contact: ContactId(Uuid::nil()),
            actor: Actor::LocalOwner,
        };
        for length in [1, KEY_LENGTH] {
            assert_eq!(with_key(length).check(), Ok(()));
        }
        for length in [0, KEY_LENGTH + 1] {
            let mistake = with_key(length).check().expect_err("no such key");
            assert_eq!(mistake.code, "wrong_key");
        }
    }

    #[test]
    fn where_somebody_stands_has_a_json_form() {
        let id = Uuid::from_u128(7);
        let table = [
            (Stands::InLine(EnrolmentId(id)), json!({ "in-line": id })),
            (
                Stands::NotIn {
                    code: "in-before".to_owned(),
                    why: "Was in it before.".to_owned(),
                },
                json!({ "not-in": { "code": "in-before", "why": "Was in it before." } }),
            ),
        ];
        for (stands, json) in table {
            assert_eq!(serde_json::to_value(&stands).expect("JSON"), json);
            let back: Stands = serde_json::from_value(json).expect("the same");
            assert_eq!(back, stands);
        }
        for reason in LeaveReason::ALL {
            let json = serde_json::to_value(reason).expect("JSON");
            assert_eq!(json, reason.code());
            assert_ne!(reason.code(), MERGED);
        }
        let table = [
            (
                LeaveFrom::Automation(AutomationId(id)),
                json!({ "automation": id }),
            ),
            (
                LeaveFrom::Audience(AudienceId(id)),
                json!({ "audience": id }),
            ),
            (LeaveFrom::Everything, json!("everything")),
        ];
        for (from, json) in table {
            assert_eq!(serde_json::to_value(from).expect("JSON"), json);
        }
    }
}
