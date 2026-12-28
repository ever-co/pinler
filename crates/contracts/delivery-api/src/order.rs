// SPDX-License-Identifier: Apache-2.0
//! The one order in which every message is asked about before it goes out, and which reason speaks against which purpose.
//!
//! It stands here as data. The module `delivery` and the fake both walk it, and the guide shows it, so it is one fact and
//! not three.

use ever_pinler_approvals_api::PurposeKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::reason::BlockReason;

/// How a message stands.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum MessageState {
    /// It waits for its time or its turn.
    Waiting,
    /// Something holds it that can end: a sender that is not ready, the pace, a pause.
    Held,
    /// It is being handed over.
    Sending,
    /// The mail service took it.
    Sent,
    /// It arrived.
    Delivered,
    /// It came back.
    Bounced,
    /// The person marked it as spam.
    Complained,
    /// Something speaks against it, so it never goes out.
    Blocked,
    /// The mail service refused it.
    Failed,
    /// Somebody stopped it, or it waited too long.
    Stopped,
    /// It was handed over and no answer came back, so nobody knows. It is never sent again by itself.
    Unknown,
}

impl MessageState {
    /// Every one of them.
    pub const ALL: [Self; 11] = [
        Self::Waiting,
        Self::Held,
        Self::Sending,
        Self::Sent,
        Self::Delivered,
        Self::Bounced,
        Self::Complained,
        Self::Blocked,
        Self::Failed,
        Self::Stopped,
        Self::Unknown,
    ];

    /// Whether it can still be stopped or held: it did not leave, and nothing ended it.
    #[must_use]
    pub const fn has_not_left(self) -> bool {
        matches!(self, Self::Waiting | Self::Held)
    }
}

/// One step before a message is out.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// Whether the list "do not write" speaks against it, for every address of the person, and whether they are made up.
    DoNotWrite,
    /// Whether whoever issued the proof still stands by it, and whether the yes covers this text, sender and person.
    Proof,
    /// Whether the country of the person allows a letter.
    Country,
    /// Whether the sender may send: the records of its domain, its connection, no pause.
    Sender,
    /// Whether it is its turn: the sender, the domain that receives it, the workspace, the ceiling for letters, the yes.
    Pace,
    /// It goes out, once, with the number it got when it was queued.
    Send,
    /// What became of it is written down and told.
    Record,
}

/// The seven steps in their order. The first "no" ends it, and there is no way around one of them, for a test neither.
pub const STEPS: [Step; 7] = [
    Step::DoNotWrite,
    Step::Proof,
    Step::Country,
    Step::Sender,
    Step::Pace,
    Step::Send,
    Step::Record,
];

impl Step {
    /// What a "no" makes of the message. The last step asks nothing.
    #[must_use]
    pub const fn no_makes_it(self) -> Option<MessageState> {
        match self {
            Self::DoNotWrite | Self::Proof | Self::Country => Some(MessageState::Blocked),
            Self::Sender | Self::Pace => Some(MessageState::Held),
            Self::Send => Some(MessageState::Unknown),
            Self::Record => None,
        }
    }
}

impl BlockReason {
    /// The step that finds it.
    #[must_use]
    pub const fn found_by(self) -> Step {
        match self {
            Self::UnsubscribeAll
            | Self::Complaint
            | Self::HardBounce
            | Self::Erased
            | Self::Legal
            | Self::Manual
            | Self::NotThisProduct
            | Self::NotThisAudience
            | Self::Example
            | Self::NoAddress
            | Self::SharedAddress => Step::DoNotWrite,
            Self::NoProof | Self::SourceForbids => Step::Proof,
            Self::Country => Step::Country,
        }
    }

    /// Whether it speaks against a message for this purpose.
    ///
    /// An answer goes to an address that failed before: whoever writes from it shows that it lives. "Never again" ends an
    /// answer through its proof, which then holds no more.
    #[must_use]
    pub const fn blocks(self, purpose: PurposeKind) -> bool {
        use PurposeKind::{Marketing, Outreach, Reply, Service};
        match self {
            Self::Example | Self::NoAddress | Self::Erased | Self::Legal => true,
            Self::HardBounce => matches!(purpose, Service | Marketing | Outreach),
            Self::Complaint | Self::NoProof => matches!(purpose, Marketing | Outreach | Reply),
            Self::UnsubscribeAll
            | Self::Manual
            | Self::NotThisProduct
            | Self::NotThisAudience
            | Self::SourceForbids => matches!(purpose, Marketing | Outreach),
            Self::Country => matches!(purpose, Outreach),
            Self::SharedAddress => matches!(purpose, Marketing),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn what_can_never_be_sent_is_asked_before_what_can_wait() {
        let nos = STEPS.map(Step::no_makes_it);
        let expected = [
            Some(MessageState::Blocked),
            Some(MessageState::Blocked),
            Some(MessageState::Blocked),
            Some(MessageState::Held),
            Some(MessageState::Held),
            Some(MessageState::Unknown),
            None,
        ];
        assert_eq!(nos, expected);
        assert_eq!(BTreeSet::from(STEPS).len(), 7);
    }

    #[test]
    fn every_reason_is_found_by_a_step_that_blocks() {
        for reason in BlockReason::ALL {
            let made = reason.found_by().no_makes_it();
            assert_eq!(made, Some(MessageState::Blocked), "{reason:?}");
        }
    }

    #[test]
    fn only_what_has_not_left_can_be_stopped() {
        let can = MessageState::ALL.map(MessageState::has_not_left);
        assert_eq!(can.iter().filter(|one| **one).count(), 2);
        assert!(!MessageState::Sending.has_not_left());
    }
}
