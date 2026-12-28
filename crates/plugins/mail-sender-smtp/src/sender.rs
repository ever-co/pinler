// SPDX-License-Identifier: Apache-2.0
//! The seam over a mail server.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_mail_sender_api::failure::callback_refused;
use ever_pinler_mail_sender_api::{
    CallbackRead, DomainAsk, DomainState, FindAsk, Found, LookUp, MailSender, Outgoing, RawRequest,
    Repeats, SenderDescription, SentMail, ServerHost, Stream,
};
use ever_pinler_mail_service::{largest_whole_mail, sent, whole_mail};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::Verified;
use ever_pinler_smtp_talk::{Server, Talk, Trouble};
use time::OffsetDateTime;

use crate::account::{self, Account};
use crate::refusals;

/// The header with our key.
pub const KEY_HEADER: &str = "X-Pinler-Key";
/// The header with the stream, for a server that sorts its mail by one. SMTP has one way for everything.
pub const STREAM_HEADER: &str = "X-Pinler-Stream";

/// The longest talk. A server may look through a mail for a while before it says yes.
const TALK_MS: u64 = 100_000;

/// The sender of one account.
pub struct SmtpSender {
    host: HostHandle,
}

impl SmtpSender {
    /// The sender for the account in this handle.
    #[must_use]
    pub const fn new(host: HostHandle) -> Self {
        Self { host }
    }

    /// Connects and signs in, then does what it is asked to and says goodbye.
    async fn talk(&self, account: &Account, our_name: &str) -> Answer<Talk> {
        let told =
            |trouble: Trouble| refusals::error(account.host.as_str(), account.port, &trouble);
        let server = Server {
            host: account.host.as_str(),
            port: account.port,
            encryption: account.encryption,
            our_name,
            timeout_ms: TALK_MS,
        };
        let wires = self.host.wires()?;
        let mut talk = Talk::begin(wires.as_ref(), &server).await.map_err(told)?;
        let signed_in = talk.sign_in(&account.user, &account.password).await;
        signed_in.map_err(told)?;
        Ok(talk)
    }

    /// Signs in and leaves again. Nothing is sent.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        match self.signs_in().await {
            Ok(host) => {
                let host = host.as_str();
                let note = format!("Pinler can sign in at {host}. No e-mail was sent.");
                Ok(Verified::Works { note: Some(note) })
            }
            Err(error) => refused(error),
        }
    }

    async fn signs_in(&self) -> Answer<ServerHost> {
        let account = account::read(&self.host)?;
        let talk = self.talk(&account, domain_of(&account.user)).await?;
        talk.end().await;
        Ok(account.host)
    }
}

/// A no that a person can do something about is an answer of the check, and everything else an error of it.
fn refused(error: CallError) -> Answer<Verified> {
    match (error.kind, &error.person) {
        (Failure::Halt, Some(sentence)) => {
            let sentence = sentence.clone();
            Ok(Verified::Refused { sentence })
        }
        _ => Err(error),
    }
}

fn can() -> SenderDescription {
    SenderDescription {
        streams: vec![Stream::Service, Stream::Bulk],
        reports: Vec::new(),
        callback: None,
        repeats: Repeats::NotSafe,
        look_up: LookUp::CannotSay,
        takes_mail_in: false,
        keeps_message_id: true,
        largest_mail: largest_whole_mail(),
        most_a_second: None,
        most_a_day: None,
        checks_domains: false,
    }
}

/// The part behind the `@`, by which we greet a server.
fn domain_of(address: &str) -> &str {
    address.rsplit_once('@').map_or("", |(_, domain)| domain)
}

/// The bytes of the mail, with our key and its stream before its own headers.
fn written(mail: &Outgoing, now: OffsetDateTime) -> Answer<Vec<u8>> {
    let stream = match mail.stream {
        Stream::Service => "service",
        Stream::Bulk => "bulk",
    };
    let own = [(KEY_HEADER, mail.key.as_str()), (STREAM_HEADER, stream)];
    whole_mail("SMTP", mail, &own, now)
}

#[async_trait]
impl MailSender for SmtpSender {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(can())
    }

    async fn domain(&self, _: &Call, _: DomainAsk) -> Answer<DomainState> {
        Ok(DomainState {
            verified: true,
            records: Vec::new(),
            note: None,
        })
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        mail.check(&can())?;
        let bytes = written(&mail, self.host.now())?;
        let account = account::read(&self.host)?;
        let from = mail.from.address.as_str();
        let mut talk = self.talk(&account, domain_of(from)).await?;
        let handed_over = talk.hand_over(from, mail.to.as_str(), &bytes).await;
        talk.end().await;
        let told =
            |trouble: Trouble| refusals::error(account.host.as_str(), account.port, &trouble);
        handed_over.map_err(told)?;
        // A server gives no id that means something later, so the number of the mail is its id.
        sent(Some(mail.message_id.as_str()), mail.message_id.clone())
    }

    async fn find(&self, _: &Call, _: FindAsk) -> Answer<Found> {
        Ok(Found::CannotSay)
    }

    async fn read_callback(&self, _: &Call, _: RawRequest) -> Answer<CallbackRead> {
        Err(callback_refused("none are sent"))
    }
}
