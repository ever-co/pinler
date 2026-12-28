// SPDX-License-Identifier: Apache-2.0
//! What several tables keep in the same way: the closed lists of words, who did something, and the hours of a week.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::actor::Actor;
use ever_pinler_delivery_api as api;
use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

/// A list of the contract as a column keeps it, with the way there and back. The two cannot part: a value the contract
/// gets and this list does not have stops the build.
macro_rules! of_the_contract {
    ($(#[$meta:meta])* $name:ident { $($(#[$about:meta])* $value:ident = $text:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
        #[sea_orm(rs_type = "String", db_type = "Text")]
        pub(crate) enum $name {
            $($(#[$about])* #[sea_orm(string_value = $text)] $value,)+
        }

        impl From<api::$name> for $name {
            fn from(value: api::$name) -> Self {
                match value {
                    $(api::$name::$value => Self::$value,)+
                }
            }
        }

        impl From<$name> for api::$name {
            fn from(value: $name) -> Self {
                match value {
                    $($name::$value => Self::$value,)+
                }
            }
        }
    };
}

of_the_contract! {
    /// Why a sender is paused.
    PauseReason {
        /// Somebody paused it.
        ByHand = "by-hand",
        /// Too many addresses take no mail.
        Bounces = "bounces",
        /// Too many people marked its mail as spam.
        Complaints = "complaints",
        /// A record of its domain is missing.
        Domain = "domain",
        /// The mail service refused the sign-in.
        Login = "login",
    }
}

of_the_contract! {
    /// Why somebody is on the list.
    EntryReason {
        /// They want no mail at all.
        UnsubscribeAll = "unsubscribe-all",
        /// They marked a mail as spam.
        Complaint = "complaint",
        /// Their address does not exist.
        HardBounce = "hard-bounce",
        /// They asked to be erased.
        Erased = "erased",
        /// The law forbids it.
        Legal = "legal",
        /// Somebody here put them or their company there.
        Manual = "manual",
        /// They want nothing more from this product.
        NotThisProduct = "not-this-product",
        /// They left this audience.
        NotThisAudience = "not-this-audience",
    }
}

/// How far an entry of the list goes. Which project or audience stands beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum BlockLevel {
    /// Every project of the workspace.
    #[sea_orm(string_value = "workspace")]
    Workspace,
    /// The project it came to.
    #[sea_orm(string_value = "project")]
    Project,
    /// One audience of it.
    #[sea_orm(string_value = "audience")]
    Audience,
}

/// What lifted an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum LiftedAs {
    /// An owner, in person.
    #[sea_orm(string_value = "owner")]
    Owner,
    /// A person who corrected how an answer was sorted.
    #[sea_orm(string_value = "sorted-wrongly")]
    SortedWrongly,
    /// The person themselves, by signing up again.
    #[sea_orm(string_value = "signed-up-again")]
    SignedUpAgain,
}

/// Whether a sender has everything it needs. That it is paused stands in rows of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum SenderSetup {
    /// Something is missing. It writes to members of the workspace only.
    #[sea_orm(string_value = "testing")]
    Testing,
    /// Everything is there.
    #[sea_orm(string_value = "open")]
    Open,
}

/// How far a domain is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum DomainState {
    /// Its records were never all there.
    #[sea_orm(string_value = "waiting")]
    Waiting,
    /// They are there.
    #[sea_orm(string_value = "proven")]
    Proven,
    /// They were there, and one of them is gone.
    #[sea_orm(string_value = "broken")]
    Broken,
}

/// Who did something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct By(pub(crate) Actor);

/// What a sender is used for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Uses(pub(crate) BTreeSet<PurposeKind>);

/// When mail goes out, by what it is for. A purpose that is not here has the default of that purpose: a letter goes out from
/// Monday to Friday between 8 and 18, a newsletter and an answer at any time. Service mail is never here, because somebody
/// waits for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Hours(pub(crate) BTreeMap<PurposeKind, When>);

/// When mail of one purpose goes out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum When {
    /// At any time, because somebody chose that.
    AnyTime,
    /// In these hours.
    Within(Week),
}

/// Hours of a week, in the time zone beside them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Week {
    /// The days, from 1 for Monday to 7 for Sunday.
    pub(crate) days: BTreeSet<u8>,
    /// The first hour, from 0 to 23.
    pub(crate) from: u8,
    /// The hour at which it ends, from 1 to 24.
    pub(crate) to: u8,
}
