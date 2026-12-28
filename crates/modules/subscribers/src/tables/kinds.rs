// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database.

use ever_pinler_subscribers_api::{AudiencePurpose, MembershipState, SignupOutcome, WithdrawnHow};
use sea_orm::entity::prelude::*;

/// What people join an audience for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum StoredPurpose {
    Newsletter,
    Waitlist,
    Demo,
    Updates,
}

/// Whether somebody who signs up has to open a link in a mail first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum OptIn {
    Double,
    /// Not where the page showed the text they agree to.
    Single,
}

/// Whom an audience is for, and what a key may write to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum Environment {
    Live,
    /// For a site that is being built. A key of such a site never reaches a live audience.
    Test,
}

/// Where a person stands in an audience.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum StoredState {
    Pending,
    Subscribed,
    Unsubscribed,
    Bounced,
    Complained,
    Archived,
    Ineligible,
}

/// What a row of the record of consents says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum ConsentKind {
    Signup,
    Confirmation,
    Unsubscribe,
    Import,
    Operator,
    Suppression,
    Erasure,
}

/// What came of a sign-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum StoredOutcome {
    CreatedPending,
    CreatedSubscribed,
    AlreadySubscribed,
    AlreadyPending,
    PreviouslyUnsubscribed,
    Suppressed,
}

/// How somebody said it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum Method {
    /// With a tick beside a text.
    Tick,
    /// With the button of a form.
    Button,
    /// On the page a link in a mail opens.
    Link,
    /// With the button of their mail program.
    MailProgram,
    /// In a reply.
    Reply,
    /// A site says that its user is signed in with this address.
    OwnAddress,
    /// Somebody of the team did it.
    ByHand,
}

/// Both lists hold the same values, so each is the other one by name.
macro_rules! same_values {
    ($stored:ident, $told:ident: $($value:ident),*) => {
        impl From<$told> for $stored {
            fn from(value: $told) -> Self {
                match value {
                    $($told::$value => Self::$value,)*
                }
            }
        }

        impl From<$stored> for $told {
            fn from(value: $stored) -> Self {
                match value {
                    $($stored::$value => Self::$value,)*
                }
            }
        }
    };
}

same_values!(StoredPurpose, AudiencePurpose: Newsletter, Waitlist, Demo, Updates);
same_values!(StoredState, MembershipState:
    Pending, Subscribed, Unsubscribed, Bounced, Complained, Archived, Ineligible);
same_values!(StoredOutcome, SignupOutcome:
    CreatedPending, CreatedSubscribed, AlreadySubscribed, AlreadyPending, PreviouslyUnsubscribed, Suppressed);

impl From<WithdrawnHow> for Method {
    fn from(how: WithdrawnHow) -> Self {
        match how {
            WithdrawnHow::Link => Self::Link,
            WithdrawnHow::MailProgram => Self::MailProgram,
            WithdrawnHow::Reply => Self::Reply,
            WithdrawnHow::ByHand => Self::ByHand,
        }
    }
}
