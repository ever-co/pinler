// SPDX-License-Identifier: Apache-2.0
//! The proof that somebody agreed to the mail of an audience.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::membership::{AudienceId, Membership, MembershipId};

/// Why somebody gets no mail of an audience.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NoConsent {
    /// They never joined it.
    NotOnList,
    /// They did not confirm.
    WaitingToConfirm,
    /// They left.
    Left,
    /// Their address takes no mail.
    Bounced,
    /// They marked a mail as spam.
    Complained,
    /// They are put away.
    Archived,
    /// The import they came with has no usable consent.
    NoUsableConsent,
}

impl NoConsent {
    /// What a person reads beside a name.
    #[must_use]
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::NotOnList => "Never joined this audience.",
            Self::WaitingToConfirm => "Has not confirmed yet.",
            Self::Left => "Left this audience.",
            Self::Bounced => "The address does not take mail.",
            Self::Complained => "Marked a mail as spam.",
            Self::Archived => "Is archived.",
            Self::NoUsableConsent => "Came with an import that had no usable consent.",
        }
    }
}

/// That somebody agreed to get the mail of one audience, and still did when this was made.
///
/// Only the module `subscribers` issues one. Nobody else can write one down:
///
/// ```compile_fail,E0451
/// # use ever_pinler_subscribers_api::{AudienceId, ConsentProof, MembershipId};
/// # use ever_pinler_core::id::ContactId;
/// # use ever_pinler_projects_api::ProjectId;
/// # fn made(
/// #     project: ProjectId, audience: AudienceId, membership: MembershipId, contact: ContactId,
/// #     since: time::OffsetDateTime,
/// # ) -> ConsentProof {
/// ConsentProof { project, audience, membership, contact, language: None, since }
/// # }
/// ```
///
/// It can be read back from JSON, so it guards against mistakes and is no lock. `delivery` asks whether it still holds
/// right before the send.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ConsentProof {
    project: ProjectId,
    audience: AudienceId,
    membership: MembershipId,
    contact: ContactId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<Language>,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    since: OffsetDateTime,
}

impl ConsentProof {
    /// The proof for this membership of an audience of this project, or why there is none.
    pub fn issue(project: ProjectId, membership: &Membership) -> Result<Self, NoConsent> {
        if let Some(missing) = membership.state.missing() {
            return Err(missing);
        }
        Ok(Self {
            project,
            audience: membership.audience,
            membership: membership.id,
            contact: membership.contact,
            language: membership.language.clone(),
            since: membership.since,
        })
    }

    /// The project of the audience.
    #[must_use]
    pub const fn project(&self) -> ProjectId {
        self.project
    }

    /// The audience they agreed to.
    #[must_use]
    pub const fn audience(&self) -> AudienceId {
        self.audience
    }

    /// The membership it stands on.
    #[must_use]
    pub const fn membership(&self) -> MembershipId {
        self.membership
    }

    /// Who agreed.
    #[must_use]
    pub const fn contact(&self) -> ContactId {
        self.contact
    }

    /// The language they chose for this audience, when they did.
    #[must_use]
    pub const fn language(&self) -> Option<&Language> {
        self.language.as_ref()
    }

    /// Since when they are subscribed.
    #[must_use]
    pub const fn since(&self) -> OffsetDateTime {
        self.since
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::membership::MembershipState;

    #[test]
    fn only_somebody_who_is_subscribed_has_a_proof() {
        let table = [
            (MembershipState::Subscribed, None),
            (
                MembershipState::Pending,
                Some(("waiting-to-confirm", "Has not confirmed yet.")),
            ),
            (
                MembershipState::Unsubscribed,
                Some(("left", "Left this audience.")),
            ),
            (
                MembershipState::Bounced,
                Some(("bounced", "The address does not take mail.")),
            ),
            (
                MembershipState::Complained,
                Some(("complained", "Marked a mail as spam.")),
            ),
            (
                MembershipState::Archived,
                Some(("archived", "Is archived.")),
            ),
            (
                MembershipState::Ineligible,
                Some((
                    "no-usable-consent",
                    "Came with an import that had no usable consent.",
                )),
            ),
        ];
        let project = ProjectId(Uuid::from_u128(1));
        for (state, expected) in table {
            let membership = Membership {
                id: MembershipId(Uuid::from_u128(2)),
                audience: AudienceId(Uuid::from_u128(3)),
                contact: ContactId(Uuid::from_u128(4)),
                state,
                language: None,
                since: datetime!(2026-03-02 09:00 UTC),
            };
            let proof = ConsentProof::issue(project, &membership);
            let missing = proof.err().map(|missing| {
                let code = serde_json::to_value(missing).expect("JSON");
                (code, missing.sentence())
            });
            let expected = expected.map(|(code, sentence)| (code.into(), sentence));
            assert_eq!(missing, expected, "{state:?}");
        }
        let never = NoConsent::NotOnList;
        assert_eq!(never.sentence(), "Never joined this audience.");
    }
}
