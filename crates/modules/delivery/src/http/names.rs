// SPDX-License-Identifier: Apache-2.0
//! The closed lists of words the operations use.

use ever_pinler_delivery_api::{BlockReason, EntryReason, Level, LiftedBy};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::blocks::Source;
use crate::tables::kinds::{BlockLevel, LiftedAs};

/// How far an entry goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DoNotWriteLevel)]
pub(crate) enum LevelName {
    /// Every project of the workspace.
    Workspace,
    /// This project.
    Project,
    /// One audience of it.
    Audience,
}

impl LevelName {
    /// The level with the audience beside it.
    pub(super) const fn of(level: Level) -> (Self, Option<Uuid>) {
        match level {
            Level::Workspace => (Self::Workspace, None),
            Level::Project => (Self::Project, None),
            Level::Audience(audience) => (Self::Audience, Some(audience.uuid())),
        }
    }
}

impl From<LevelName> for BlockLevel {
    fn from(name: LevelName) -> Self {
        match name {
            LevelName::Workspace => Self::Workspace,
            LevelName::Project => Self::Project,
            LevelName::Audience => Self::Audience,
        }
    }
}

/// How far an entry goes that somebody makes by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DoNotWriteScope)]
pub(crate) enum ByHandLevel {
    /// Every project of the workspace.
    Workspace,
    /// This project.
    Project,
}

impl From<ByHandLevel> for Level {
    fn from(level: ByHandLevel) -> Self {
        match level {
            ByHandLevel::Workspace => Self::Workspace,
            ByHandLevel::Project => Self::Project,
        }
    }
}

/// Why somebody gets no mail. The list has the first eight; the others are found while it is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DoNotWriteReason)]
pub(crate) enum ReasonName {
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
    /// They are made up.
    Example,
    /// No address of theirs is known.
    NoAddress,
    /// Several people read this address, and the project leaves such addresses out.
    SharedAddress,
}

impl ReasonName {
    /// The reason of an entry. Nothing for one that stands on no list.
    pub(super) const fn on_the_list(self) -> Option<EntryReason> {
        match self {
            Self::UnsubscribeAll => Some(EntryReason::UnsubscribeAll),
            Self::Complaint => Some(EntryReason::Complaint),
            Self::HardBounce => Some(EntryReason::HardBounce),
            Self::Erased => Some(EntryReason::Erased),
            Self::Legal => Some(EntryReason::Legal),
            Self::Manual => Some(EntryReason::Manual),
            Self::NotThisProduct => Some(EntryReason::NotThisProduct),
            Self::NotThisAudience => Some(EntryReason::NotThisAudience),
            Self::Example | Self::NoAddress | Self::SharedAddress => None,
        }
    }

    /// The name of a reason the list can answer. The proof of a consent and the rules of a country are asked elsewhere.
    pub(super) const fn of(reason: BlockReason) -> Option<Self> {
        match reason {
            BlockReason::UnsubscribeAll => Some(Self::UnsubscribeAll),
            BlockReason::Complaint => Some(Self::Complaint),
            BlockReason::HardBounce => Some(Self::HardBounce),
            BlockReason::Erased => Some(Self::Erased),
            BlockReason::Legal => Some(Self::Legal),
            BlockReason::Manual => Some(Self::Manual),
            BlockReason::NotThisProduct => Some(Self::NotThisProduct),
            BlockReason::NotThisAudience => Some(Self::NotThisAudience),
            BlockReason::Example => Some(Self::Example),
            BlockReason::NoAddress => Some(Self::NoAddress),
            BlockReason::SharedAddress => Some(Self::SharedAddress),
            BlockReason::NoProof | BlockReason::SourceForbids | BlockReason::Country => None,
        }
    }
}

impl From<EntryReason> for ReasonName {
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

/// How an entry came to the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DoNotWriteSource)]
pub(crate) enum SourceName {
    /// Somebody typed it here.
    Hand,
    /// It came with a list from elsewhere.
    List,
    /// A mail or an answer caused it.
    Record,
}

impl From<SourceName> for Source {
    fn from(name: SourceName) -> Self {
        match name {
            SourceName::Hand => Self::Hand,
            SourceName::List => Self::List,
            SourceName::Record => Self::Record,
        }
    }
}

/// Who can take an entry back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DoNotWriteLiftedBy)]
pub(crate) enum LiftsName {
    /// An owner, in person, with a reason.
    Owner,
    /// The person themselves, by signing up again and confirming.
    Person,
    /// Nobody.
    Nobody,
}

impl From<LiftedBy> for LiftsName {
    fn from(by: LiftedBy) -> Self {
        match by {
            LiftedBy::Owner => Self::Owner,
            LiftedBy::ThePerson => Self::Person,
            LiftedBy::Nobody => Self::Nobody,
        }
    }
}

/// What took an entry back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DoNotWriteLiftedAs)]
pub(crate) enum LiftedAsName {
    /// An owner, with a reason.
    Owner,
    /// Somebody who corrected how an answer was sorted.
    SortedWrongly,
    /// The person themselves, by signing up again.
    SignedUpAgain,
}

impl From<LiftedAs> for LiftedAsName {
    fn from(lifted: LiftedAs) -> Self {
        match lifted {
            LiftedAs::Owner => Self::Owner,
            LiftedAs::SortedWrongly => Self::SortedWrongly,
            LiftedAs::SignedUpAgain => Self::SignedUpAgain,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_has_the_same_name_everywhere() {
        for reason in BlockReason::ALL {
            let Some(name) = ReasonName::of(reason) else {
                continue;
            };
            let [here, there] = [serde_json::to_value(name), serde_json::to_value(reason)];
            assert_eq!(here.expect("JSON"), there.expect("JSON"));
        }
        for reason in EntryReason::ALL {
            assert_eq!(ReasonName::from(reason).on_the_list(), Some(reason));
        }
    }
}
