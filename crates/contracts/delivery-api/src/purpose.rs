// SPDX-License-Identifier: Apache-2.0
//! What a message is for, together with what shows that it may be sent.

use ever_pinler_approvals_api::{Approval, PurposeKind};
use ever_pinler_core::id::ContactId;
use ever_pinler_inbox_api::ReplyProof;
use ever_pinler_people_api::OutreachProof;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::ConsentProof;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

use crate::reason::BlockReason;

/// Why something goes out that nobody has to approve. The list is closed, so that no newsletter calls itself service: a new
/// reason is a change of this contract.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceReason {
    /// "Please confirm your address", to somebody who just typed it.
    ConfirmSignUp,
    /// The answer to a sign-up, such as "you are in already".
    SignUpAnswer,
    /// What the law asks us to say, such as "here is your data" and "you were erased".
    AccessRequest,
    /// A test, to the person who presses the button and to nobody else.
    TestToMyself,
}

impl ServiceReason {
    /// Every one of them.
    pub const ALL: [Self; 4] = [
        Self::ConfirmSignUp,
        Self::SignUpAnswer,
        Self::AccessRequest,
        Self::TestToMyself,
    ];

    /// How long it still goes out to somebody who was erased, counted from the time they asked for it themselves. They can
    /// sign up again, and hear within the month the law gives us what became of their request. Nothing else reaches them.
    #[must_use]
    pub const fn reaches_the_erased_for(self) -> Option<Duration> {
        match self {
            Self::ConfirmSignUp => Some(Duration::HOUR),
            Self::AccessRequest => Some(Duration::days(30)),
            Self::SignUpAnswer | Self::TestToMyself => None,
        }
    }

    fn reaches_the_erased(self, asked_at: Option<OffsetDateTime>, now: OffsetDateTime) -> bool {
        let (Some(most), Some(asked_at)) = (self.reaches_the_erased_for(), asked_at) else {
            return false;
        };
        // Two clocks are never quite the same.
        (-Duration::MINUTE..=most).contains(&(now - asked_at))
    }
}

/// What shows that somebody may get marketing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MarketingProof {
    /// They joined an audience and confirmed it.
    Consent(ConsentProof),
}

/// What a message is for. Each member holds what shows that it may be sent, so a message without it cannot be written down.
///
/// Marketing needs a consent:
///
/// ```compile_fail,E0063
/// # use ever_pinler_approvals_api::Approval;
/// # use ever_pinler_delivery_api::Purpose;
/// # fn made(approval: Approval) -> Purpose {
/// Purpose::Marketing { approval }
/// # }
/// ```
///
/// A letter needs a source that does not forbid it:
///
/// ```compile_fail,E0063
/// # use ever_pinler_approvals_api::Approval;
/// # use ever_pinler_delivery_api::Purpose;
/// # fn made(approval: Approval) -> Purpose {
/// Purpose::Outreach { approval }
/// # }
/// ```
///
/// An answer needs a message of the person:
///
/// ```compile_fail,E0063
/// # use ever_pinler_approvals_api::Approval;
/// # use ever_pinler_delivery_api::Purpose;
/// # fn made(approval: Approval) -> Purpose {
/// Purpose::Reply { approval }
/// # }
/// ```
///
/// And each of the three needs a yes of a person:
///
/// ```compile_fail,E0063
/// # use ever_pinler_delivery_api::{MarketingProof, Purpose};
/// # fn made(proof: MarketingProof) -> Purpose {
/// Purpose::Marketing { proof }
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Purpose {
    /// Something the person set off themselves. Its text comes from a version somebody approved.
    Service {
        /// Which one of the few there are.
        reason: ServiceReason,
        /// When the person asked for it themselves: when they pressed the button of a sign-up, or sent their request. It is
        /// left out for whatever the project sets off, such as a confirmation it sends again.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "time::serde::rfc3339::option"
        )]
        #[schemars(with = "Option<String>", extend("format" = "date-time"))]
        asked_at: Option<OffsetDateTime>,
    },
    /// A newsletter, a welcome, a series to people who joined.
    Marketing {
        /// Why they may get it.
        proof: MarketingProof,
        /// Who said yes to it.
        approval: Approval,
    },
    /// One letter to one person who did not join anything.
    Outreach {
        /// Where their address comes from.
        proof: OutreachProof,
        /// Who said yes to it.
        approval: Approval,
    },
    /// An answer in a conversation.
    Reply {
        /// What they wrote.
        proof: ReplyProof,
        /// Who said yes to it.
        approval: Approval,
    },
}

/// Whom a proof is about, and in which project it counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProofIsFor {
    /// The project.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
}

impl Purpose {
    /// The purpose without its proof.
    #[must_use]
    pub const fn kind(&self) -> PurposeKind {
        match self {
            Self::Service { .. } => PurposeKind::Service,
            Self::Marketing { .. } => PurposeKind::Marketing,
            Self::Outreach { .. } => PurposeKind::Outreach,
            Self::Reply { .. } => PurposeKind::Reply,
        }
    }

    /// The yes it holds. Service mail has none.
    #[must_use]
    pub const fn approval(&self) -> Option<&Approval> {
        match self {
            Self::Service { .. } => None,
            Self::Marketing { approval, .. }
            | Self::Outreach { approval, .. }
            | Self::Reply { approval, .. } => Some(approval),
        }
    }

    /// Whom its proof is about. A message to anybody else has no proof. Service mail has none either.
    #[must_use]
    pub const fn proof_is_for(&self) -> Option<ProofIsFor> {
        let (project, contact) = match self {
            Self::Service { .. } => return None,
            Self::Marketing {
                proof: MarketingProof::Consent(proof),
                ..
            } => (proof.project(), proof.contact()),
            Self::Outreach { proof, .. } => (proof.project(), proof.contact()),
            Self::Reply { proof, .. } => (proof.project(), proof.contact()),
        };
        Some(ProofIsFor { project, contact })
    }

    /// Whether this reason speaks against it at this time: what [`BlockReason::blocks`] says of its kind, but for the two
    /// service mails an erased person asked for themselves.
    #[must_use]
    pub fn is_blocked_by(&self, reason: BlockReason, now: OffsetDateTime) -> bool {
        match (self, reason) {
            (
                Self::Service {
                    reason: service,
                    asked_at,
                },
                BlockReason::Erased,
            ) => !service.reaches_the_erased(*asked_at, now),
            _ => reason.blocks(self.kind()),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-01 09:00 UTC);

    /// Which of the reasons reach an erased person who asked this long ago, or did not ask.
    fn reaching(ago: Option<Duration>) -> Vec<ServiceReason> {
        let mut reasons = ServiceReason::ALL.to_vec();
        reasons.retain(|reason| {
            let purpose = Purpose::Service {
                reason: *reason,
                asked_at: ago.map(|ago| NOW - ago),
            };
            !purpose.is_blocked_by(BlockReason::Erased, NOW)
        });
        reasons
    }

    #[test]
    fn an_erased_person_still_hears_what_they_asked_for_themselves() {
        let (confirm, request) = (ServiceReason::ConfirmSignUp, ServiceReason::AccessRequest);
        let nobody = [] as [ServiceReason; 0];
        assert_eq!(reaching(Some(Duration::ZERO)), [confirm, request]);
        assert_eq!(reaching(Some(Duration::HOUR)), [confirm, request]);
        assert_eq!(reaching(Some(Duration::minutes(61))), [request]);
        assert_eq!(reaching(Some(Duration::days(30))), [request]);
        assert_eq!(reaching(Some(Duration::days(31))), nobody);
        assert_eq!(
            reaching(Some(-Duration::DAY)),
            nobody,
            "nobody asked tomorrow"
        );
        assert_eq!(reaching(None), nobody, "the project sends it again");
    }

    #[test]
    fn the_other_reasons_count_for_service_mail_as_the_table_says() {
        for reason in ServiceReason::ALL {
            let asked_at = Some(NOW);
            let purpose = Purpose::Service { reason, asked_at };
            assert_eq!(purpose.kind(), PurposeKind::Service);
            assert_eq!((purpose.approval(), purpose.proof_is_for()), (None, None));
            assert!(purpose.is_blocked_by(BlockReason::HardBounce, NOW));
            assert!(!purpose.is_blocked_by(BlockReason::UnsubscribeAll, NOW));
        }
    }

    #[test]
    fn a_reason_of_service_mail_is_written_as_the_specification_names_it() {
        let names = ServiceReason::ALL.map(|one| serde_json::to_value(one).expect("JSON"));
        let expected = [
            "confirm-sign-up",
            "sign-up-answer",
            "access-request",
            "test-to-myself",
        ];
        assert_eq!(names, expected);
        let purpose = Purpose::Service {
            reason: ServiceReason::AccessRequest,
            asked_at: None,
        };
        let written = serde_json::to_value(&purpose).expect("JSON");
        let expected = serde_json::json!({ "service": { "reason": "access-request" } });
        assert_eq!(written, expected);
    }
}
