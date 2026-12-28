// SPDX-License-Identifier: Apache-2.0
//! The seam for a mail service that a workspace connects with its own account, `mail.sender@1`.
//!
//! Only the module `delivery` uses it. It asks once more whether the person may be written to, and then hands over one
//! [`Outgoing`] with one recipient. The mail of the installation itself, such as signing in, stays with `mail@1`.
//!
//! A mail goes out once. When the answer of the service is lost, the caller learns `outcome_unknown`. It then asks
//! [`MailSender::find`], and repeats only where [`Repeats`] says that the same key is safe. Both count only while the
//! connection is the one the mail was handed over with. After a change the mail stays unknown.
//!
//! What a service tells later comes in as a request to an address with a secret. The host takes it as it is, and the
//! plugin proves and reads it in [`MailSender::read_callback`]. Such a report can block an address. It never lifts a
//! block and never makes a consent. That a mail was opened is no report: a plugin drops it.
//!
//! A person who connects their own mail server names it by its host, read with [`ServerHost::parse`]. Nothing they type
//! turns the check of its certificate off.

pub mod failure;
#[cfg(feature = "fake")]
pub mod fake;
pub mod proof;
#[cfg(feature = "testing")]
pub mod testing;

mod callback;
mod describe;
mod domain;
mod find;
mod outgoing;
mod report;
mod server;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;

pub use callback::{CallbackRead, CallbackReply, RawRequest, RawValue};
pub use describe::{
    CallbackProof, LookUp, Repeats, SenderDescription, Stream, description_problems,
};
pub use domain::{
    DnsRecord, DomainAsk, DomainName, DomainState, NoDomain, RecordFound, RecordKind,
};
pub use find::{FindAsk, Found};
pub use outgoing::{NoSendKey, Outgoing, SendKey, SenderLine, SentMail, ServiceId};
pub use report::{About, Report, ReportId, ReportKind};
pub use server::{NoServerHost, ServerHost};

contract! {
    /// A mail service that a workspace connected with its own account.
    pub trait MailSender = "mail.sender" @ 1, Connection {
        /// What it can do. It calls nobody.
        fn describe(Nothing) -> SenderDescription as "describe", resend Safe;
        /// The DNS records it wants for a domain, and whether they are there.
        fn domain(DomainAsk) -> DomainState as "domain", resend Safe;
        /// Sends one mail to one person. Once it may have left, it is never sent again.
        fn send(Outgoing) -> SentMail as "send", resend Never;
        /// Whether a mail with this key went out. "Cannot say" is an answer, and the careful one.
        fn find(FindAsk) -> Found as "find", resend Safe;
        /// Proves a request of the service and reads the reports and the mails in it. It proves before it reads.
        fn read_callback(RawRequest) -> CallbackRead as "read-callback", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn sending_is_the_one_operation_that_is_never_repeated() {
        let operations = <dyn MailSender as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("describe", Resend::Safe, false),
            ("domain", Resend::Safe, false),
            ("send", Resend::Never, false),
            ("find", Resend::Safe, false),
            ("read-callback", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn MailSender as Contract>::CONTRACT.to_string();
        assert_eq!(name, "mail.sender@1");
    }
}
