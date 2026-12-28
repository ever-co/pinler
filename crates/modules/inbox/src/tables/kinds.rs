// SPDX-License-Identifier: Apache-2.0
//! The closed lists of words the tables keep, and who did something.

use ever_pinler_core::actor::Actor;
use ever_pinler_inbox_api as api;
use ever_pinler_mailbox_api as mailbox;
use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

/// A list of a contract as a column keeps it, with the way there and back. The two cannot part: a value the contract gets
/// and this list does not have stops the build.
macro_rules! of_a_contract {
    ($(#[$meta:meta])* $name:ident from $contract:ident { $($(#[$about:meta])* $value:ident = $text:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
        #[sea_orm(rs_type = "String", db_type = "Text")]
        pub(crate) enum $name {
            $($(#[$about])* #[sea_orm(string_value = $text)] $value,)+
        }

        impl From<$contract::$name> for $name {
            fn from(value: $contract::$name) -> Self {
                match value {
                    $($contract::$name::$value => Self::$value,)+
                }
            }
        }

        impl From<$name> for $contract::$name {
            fn from(value: $name) -> Self {
                match value {
                    $($name::$value => Self::$value,)+
                }
            }
        }
    };
}

of_a_contract! {
    /// How a conversation began.
    ConversationKind from api {
        /// With a mail of ours.
        Mail = "mail",
        /// With a form somebody filled in.
        Form = "form",
    }
}

of_a_contract! {
    /// Whose turn it is.
    ConversationState from api {
        /// An answer waits for somebody here.
        Yours = "yours",
        /// We wrote last.
        Theirs = "theirs",
        /// Somebody here put it off.
        Later = "later",
        /// Nobody waits.
        Done = "done",
    }
}

of_a_contract! {
    /// Who wrote a message.
    Direction from api {
        /// We did.
        Ours = "ours",
        /// The person did, or a program of theirs.
        Theirs = "theirs",
    }
}

of_a_contract! {
    /// What somebody wants who answered.
    AnswerClass from api {
        /// They would like to know more.
        Interested = "interested",
        /// Not now, perhaps later.
        NotNow = "not-now",
        /// They do not want it.
        NotInterested = "not-interested",
        /// They want no mail any more.
        NeverAgain = "never-again",
        /// They are away.
        Away = "away",
        /// Somebody else is the one to ask.
        WrongPerson = "wrong-person",
        /// They ask something.
        Question = "question",
        /// Something else.
        Other = "other",
    }
}

of_a_contract! {
    /// What kind of mail a program wrote.
    AutomaticKind from mailbox {
        /// Somebody is away.
        Away = "away",
        /// "We got your message."
        Received = "received",
        /// A report that a mail did or did not arrive.
        DeliveryReport = "delivery-report",
        /// A mail to a list.
        MailingList = "mailing-list",
        /// Something else that no person wrote.
        Other = "other",
    }
}

of_a_contract! {
    /// What the server that received a mail says about its sender.
    SenderProof from mailbox {
        /// It is genuine.
        Proven = "proven",
        /// It is not.
        Forged = "forged",
        /// Nothing.
        NotSaid = "not-said",
    }
}

/// How a message came here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Way {
    /// The module `delivery` sent it.
    #[sea_orm(string_value = "delivery")]
    Delivery,
    /// It was read in a mailbox.
    #[sea_orm(string_value = "mailbox")]
    Mailbox,
    /// A mail service handed it over.
    #[sea_orm(string_value = "service")]
    Service,
    /// It was read among the mails the person sent.
    #[sea_orm(string_value = "sent-folder")]
    SentFolder,
    /// Somebody noted it.
    #[sea_orm(string_value = "by-hand")]
    ByHand,
    /// A form held it.
    #[sea_orm(string_value = "form")]
    Form,
}

/// Who sorted an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum SortedBy {
    /// A sentence of the file.
    #[sea_orm(string_value = "rule")]
    Rule,
    /// A model.
    #[sea_orm(string_value = "model")]
    Model,
    /// Somebody here.
    #[sea_orm(string_value = "person")]
    Person,
}

of_a_contract! {
    /// Whether a mail to an address with a sign of ours in it arrives in a mailbox.
    SignedAddresses from mailbox {
        /// It does. This was tried.
        Arrive = "arrive",
        /// It does not. This was tried too.
        DoNotArrive = "do-not-arrive",
        /// Nobody tried.
        NotKnown = "not-known",
    }
}

/// How a mailbox is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum MailboxWay {
    /// We look into it.
    #[sea_orm(string_value = "mailbox")]
    Mailbox,
    /// A mail service hands over what comes in.
    #[sea_orm(string_value = "service")]
    Service,
}

/// How a mailbox is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum MailboxState {
    /// Answers are read.
    #[sea_orm(string_value = "works")]
    Works,
    /// Somebody paused it.
    #[sea_orm(string_value = "paused")]
    Paused,
    /// It lets nobody in until somebody changes something.
    #[sea_orm(string_value = "stopped")]
    Stopped,
    /// Its server did not answer for a while.
    #[sea_orm(string_value = "no-answer")]
    NoAnswer,
    /// An owner removed it. The row stays without its address, because figures say when answers were read.
    #[sea_orm(string_value = "removed")]
    Removed,
}

/// Who did something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct By(pub(crate) Actor);
