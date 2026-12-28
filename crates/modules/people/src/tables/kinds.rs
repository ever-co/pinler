// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database.

use ever_pinler_people_api as api;
use sea_orm::entity::prelude::*;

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
    /// How somebody got into the workspace.
    SourceKind {
        /// They signed up themselves.
        SignedUp = "signed-up",
        /// A file held them.
        Imported = "imported",
        /// Somebody typed them in.
        Typed = "typed",
        /// Somebody read them on a page.
        Page = "page",
        /// A tool found them.
        Tool = "tool",
        /// They wrote to us.
        WroteToUs = "wrote-to-us",
        /// Another system of the workspace holds them.
        Synced = "synced",
    }
}

of_the_contract! {
    /// On what ground somebody may be written to.
    Basis {
        /// They said yes.
        Consent = "consent",
        /// They bought something.
        Customer = "customer",
        /// They asked us something.
        AskedUs = "asked-us",
        /// Their address is there for business.
        BusinessContact = "business-contact",
        /// None is known.
        None = "none",
    }
}

of_the_contract! {
    /// Whether the place an address was found at lets people write to it.
    AllowsMail {
        /// It does.
        Yes = "yes",
        /// Its rules forbid it.
        No = "no",
        /// Nobody read its rules.
        Unknown = "unknown",
    }
}

/// What kind of value a fact or a field of a project holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ValueKind {
    /// A text.
    #[sea_orm(string_value = "text")]
    Text,
    /// A whole number.
    #[sea_orm(string_value = "number")]
    Number,
    /// A day.
    #[sea_orm(string_value = "day")]
    Day,
    /// Yes or no.
    #[sea_orm(string_value = "yes-or-no")]
    YesOrNo,
    /// One of several words, or an id.
    #[sea_orm(string_value = "choice")]
    Choice,
}

/// Whether a fact holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum FactState {
    /// It is what is known now.
    #[sea_orm(string_value = "current")]
    Current,
    /// Another one took its place, or somebody cleared it.
    #[sea_orm(string_value = "earlier")]
    Earlier,
}

/// Whom or what a source is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Subject {
    /// A person.
    #[sea_orm(string_value = "person")]
    Person,
    /// A company.
    #[sea_orm(string_value = "company")]
    Company,
}

/// How somebody has to do with somebody or something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum RelationKind {
    /// They look after a project or a product.
    #[sea_orm(string_value = "looks-after")]
    LooksAfter,
    /// Somebody introduced them.
    #[sea_orm(string_value = "introduced-by")]
    IntroducedBy,
}

/// What a look at the mail server of an address found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum AddressState {
    /// Nobody looked.
    #[sea_orm(string_value = "not-checked")]
    NotChecked,
    /// Its domain takes mail.
    #[sea_orm(string_value = "checked")]
    Checked,
    /// Its domain has no mail server.
    #[sea_orm(string_value = "no-mail-server")]
    NoMailServer,
    /// It is from a service for addresses nobody keeps.
    #[sea_orm(string_value = "throw-away")]
    ThrowAway,
}
