// SPDX-License-Identifier: Apache-2.0
//! Why nobody writes to somebody, and how far that goes.

use ever_pinler_subscribers_api::AudienceId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How far an entry of the list goes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    /// It holds for every project of the workspace. Where the projects are separate clients, a complaint and a "never again"
    /// hold for the one they came to.
    Workspace,
    /// It holds for the project that is named beside it.
    Project,
    /// It holds for this audience.
    Audience(AudienceId),
}

/// Who takes an entry back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiftedBy {
    /// An owner, in person, with a reason.
    Owner,
    /// The person themselves, by signing up again and confirming.
    ThePerson,
    /// Nobody.
    Nobody,
}

/// The reason of an entry of the list.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum EntryReason {
    /// They want no mail at all.
    UnsubscribeAll,
    /// They marked a mail as spam.
    Complaint,
    /// Their address does not exist.
    HardBounce,
    /// They asked to be erased.
    Erased,
    /// The law forbids it.
    Legal,
    /// Somebody here put them or their company on the list.
    Manual,
    /// They want nothing more from this product.
    NotThisProduct,
    /// They left this audience.
    NotThisAudience,
}

impl EntryReason {
    /// Every one of them.
    pub const ALL: [Self; 8] = [
        Self::UnsubscribeAll,
        Self::Complaint,
        Self::HardBounce,
        Self::Erased,
        Self::Legal,
        Self::Manual,
        Self::NotThisProduct,
        Self::NotThisAudience,
    ];

    /// Whether an entry with this reason can go this far.
    #[must_use]
    pub const fn goes_as_far_as(self, level: Level) -> bool {
        match self {
            Self::UnsubscribeAll
            | Self::Complaint
            | Self::HardBounce
            | Self::Erased
            | Self::Legal => matches!(level, Level::Workspace),
            Self::Manual => matches!(level, Level::Workspace | Level::Project),
            Self::NotThisProduct => matches!(level, Level::Project),
            Self::NotThisAudience => matches!(level, Level::Audience(_)),
        }
    }

    /// Who takes it back.
    #[must_use]
    pub const fn lifted_by(self) -> LiftedBy {
        match self {
            Self::HardBounce | Self::Complaint | Self::Manual => LiftedBy::Owner,
            Self::UnsubscribeAll | Self::NotThisProduct | Self::NotThisAudience => {
                LiftedBy::ThePerson
            }
            Self::Erased | Self::Legal => LiftedBy::Nobody,
        }
    }

    /// Whether it holds for one project alone where the projects of a workspace are separate clients. What is true of an
    /// address or the law is true for all of them.
    #[must_use]
    pub const fn is_of_one_client(self) -> bool {
        matches!(self, Self::UnsubscribeAll | Self::Complaint)
    }

    /// Whether it is about the address and not about the person: another address of theirs is free of it.
    #[must_use]
    pub const fn is_of_the_address(self) -> bool {
        matches!(self, Self::HardBounce)
    }
}

/// What a person reads when a whole company is on the list.
pub const COMPANY_SENTENCE: &str = "Somebody here put this company on the list.";

/// Why somebody gets no mail: a reason of the list, or something else that is missing or forbids it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum BlockReason {
    /// [`EntryReason::UnsubscribeAll`].
    UnsubscribeAll,
    /// [`EntryReason::Complaint`].
    Complaint,
    /// [`EntryReason::HardBounce`].
    HardBounce,
    /// [`EntryReason::Erased`].
    Erased,
    /// [`EntryReason::Legal`].
    Legal,
    /// [`EntryReason::Manual`].
    Manual,
    /// [`EntryReason::NotThisProduct`].
    NotThisProduct,
    /// [`EntryReason::NotThisAudience`].
    NotThisAudience,
    /// Nobody can show that they may get it.
    NoProof,
    /// The place their address comes from forbids it.
    SourceForbids,
    /// Their country asks for consent first.
    Country,
    /// They are made up.
    Example,
    /// No address of theirs is known.
    NoAddress,
    /// Several people read this address, and the project leaves such addresses out.
    SharedAddress,
}

impl BlockReason {
    /// Every one of them.
    pub const ALL: [Self; 14] = [
        Self::UnsubscribeAll,
        Self::Complaint,
        Self::HardBounce,
        Self::Erased,
        Self::Legal,
        Self::Manual,
        Self::NotThisProduct,
        Self::NotThisAudience,
        Self::NoProof,
        Self::SourceForbids,
        Self::Country,
        Self::Example,
        Self::NoAddress,
        Self::SharedAddress,
    ];

    /// What a person reads beside a message that was stopped or a name that is left out.
    #[must_use]
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::UnsubscribeAll => "Asked never to get mail from you again.",
            Self::Complaint => "Marked a mail as spam.",
            Self::HardBounce => "The address does not exist or takes no mail.",
            Self::Erased => "Asked to be erased.",
            Self::Legal => "Blocked for a legal reason.",
            Self::Manual => "Somebody here put this person on the list.",
            Self::NotThisProduct => "Wants nothing more from this product.",
            Self::NotThisAudience => "Left this audience.",
            Self::NoProof => "Nothing shows that this person wants or may get this.",
            Self::SourceForbids => "The place this address comes from does not allow mail to it.",
            Self::Country => "The country asks for consent first.",
            Self::Example => "This is an example. Nothing is sent to it.",
            Self::NoAddress => "No address is known.",
            Self::SharedAddress => "A shared address. This project leaves those out.",
        }
    }
}

impl From<EntryReason> for BlockReason {
    fn from(reason: EntryReason) -> Self {
        match reason {
            EntryReason::UnsubscribeAll => Self::UnsubscribeAll,
            EntryReason::Complaint => Self::Complaint,
            EntryReason::HardBounce => Self::HardBounce,
            EntryReason::Erased => Self::Erased,
            EntryReason::Legal => Self::Legal,
            EntryReason::Manual => Self::Manual,
            EntryReason::NotThisProduct => Self::NotThisProduct,
            EntryReason::NotThisAudience => Self::NotThisAudience,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_subscribers_api::SuppressedBecause;
    use uuid::Uuid;

    use super::*;

    /// The table of the specification: how far each reason goes, and who takes it back.
    #[test]
    fn each_reason_has_its_levels_and_whoever_lifts_it() {
        let audience = Level::Audience(AudienceId(Uuid::nil()));
        let [all, one, list] = [Level::Workspace, Level::Project, audience];
        let table: [(EntryReason, &[Level], LiftedBy); 8] = [
            (EntryReason::HardBounce, &[all], LiftedBy::Owner),
            (EntryReason::Complaint, &[all], LiftedBy::Owner),
            (EntryReason::UnsubscribeAll, &[all], LiftedBy::ThePerson),
            (EntryReason::Erased, &[all], LiftedBy::Nobody),
            (EntryReason::Legal, &[all], LiftedBy::Nobody),
            (EntryReason::Manual, &[all, one], LiftedBy::Owner),
            (EntryReason::NotThisProduct, &[one], LiftedBy::ThePerson),
            (EntryReason::NotThisAudience, &[list], LiftedBy::ThePerson),
        ];
        for (reason, levels, by) in table {
            for level in [all, one, list] {
                let goes = reason.goes_as_far_as(level);
                assert_eq!(goes, levels.contains(&level), "{reason:?} {level:?}");
            }
            assert_eq!(reason.lifted_by(), by, "{reason:?}");
        }
        let named: BTreeSet<EntryReason> = table.map(|row| row.0).into();
        assert_eq!(named, BTreeSet::from(EntryReason::ALL));
    }

    #[test]
    fn every_reason_has_a_sentence_of_its_own_and_the_same_name_in_both_lists() {
        let sentences: BTreeSet<&str> = BlockReason::ALL.map(BlockReason::sentence).into();
        assert_eq!(sentences.len(), 14);
        assert!(sentences.iter().all(|sentence| sentence.ends_with('.')));
        for reason in EntryReason::ALL {
            let here = serde_json::to_string(&reason).expect("JSON");
            let there = serde_json::to_string(&BlockReason::from(reason)).expect("JSON");
            assert_eq!(here, there);
        }
        // The event of `subscribers` says it in the same words.
        for reason in SuppressedBecause::ALL {
            let word = serde_json::to_value(reason).expect("JSON");
            assert!(
                serde_json::from_value::<EntryReason>(word).is_ok(),
                "{reason:?}"
            );
        }
    }
}
