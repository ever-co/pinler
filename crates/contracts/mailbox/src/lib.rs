// SPDX-License-Identifier: Apache-2.0
//! The seam for a mailbox, `mailbox@1`.
//!
//! A workspace connects its own mailbox to the plugin of that service, and the host keeps the login and opens it only
//! inside the plugin. A mailbox holds private mail, so it is read in two steps. [`Mailbox::heads`] gives who wrote,
//! when, and what is answered. It gives no subject. The module `inbox` keeps those that belong to a conversation here
//! and asks [`Mailbox::read`] for them alone. Of the others nothing is kept but the place where reading goes on.
//!
//! Nothing changes in the mailbox: no mark as read, no move, no removal. So every operation may be asked again.
//!
//! A mail service that takes mail in for a project hands it over as the same [`IncomingMail`].

pub mod failure;
#[cfg(feature = "fake")]
pub mod fake;
#[cfg(feature = "testing")]
pub mod testing;

mod check;
mod describe;
mod fit;
mod head;
mod mail;
mod opaque;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;

pub use check::{check_head, check_mail, check_page};
pub use describe::{
    FolderFound, FolderRole, HEADS_PER_PAGE, MAILS_AT_ONCE, MailboxDescription, MailboxFound,
    SignedAddresses, description_problems,
};
pub use head::{
    AutomaticKind, Head, HeadsAsk, HeadsPage, MAX_ANSWERED, MAX_RECIPIENTS, MailKey, Place,
    SenderProof, StartAt,
};
pub use mail::{
    ATTACHMENT_KIND_LENGTH, ATTACHMENT_NAME_LENGTH, ATTACHMENTS, Attachment, Content,
    DeliveryOutcome, DeliveryReport, IncomingMail, MailText, PART_BYTES, ReadAsk, ReadMail,
    ReportedAddress, SUBJECT_LENGTH,
};
pub use opaque::TextProblem;

contract! {
    /// A mailbox that a workspace connected with its own account.
    pub trait Mailbox = "mailbox" @ 1, Connection {
        /// What it can do. It calls nobody.
        fn describe(Nothing) -> MailboxDescription as "describe", resend Safe;
        /// Signs in and opens each folder. A folder that is not there is left out.
        fn check(Nothing) -> MailboxFound as "check", resend Safe;
        /// The heads of new mails of one folder, in the order they came into it, and the place where the next page goes on.
        fn heads(HeadsAsk) -> HeadsPage as "heads", resend Safe;
        /// Some mails whole, in the order asked. The contents of attachments are never read.
        fn read(ReadAsk) -> Vec<ReadMail> as "read", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn every_operation_only_reads() {
        let operations = <dyn Mailbox as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected =
            ["describe", "check", "heads", "read"].map(|name| (name, Resend::Safe, false));
        assert_eq!(marks, expected);
        let name = <dyn Mailbox as Contract>::CONTRACT.to_string();
        assert_eq!(name, "mailbox@1");
    }
}
