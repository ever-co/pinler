// SPDX-License-Identifier: Apache-2.0
//! The seam over Resend.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Failure, Nothing};
use ever_pinler_mail_api::MessageId;
use ever_pinler_mail_sender_api::{
    CallbackProof, CallbackRead, DomainAsk, DomainState, FindAsk, Found, LookUp, MailSender,
    Outgoing, RawRequest, Repeats, SenderDescription, SentMail, Stream,
};
use ever_pinler_mail_service::{hand_over, read_json, sent};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::Method;
use ever_pinler_plugin_api::plugin::Verified;
use serde::Deserialize;

use crate::domains;
use crate::reports::{self, REPORTS, WINDOW_MINUTES};
use crate::wire::{MAY_NOT_READ, body, read, refused, request};

/// The largest mail this plugin hands over. Resend takes 40 MB after everything in it was written in base64.
pub const LARGEST_MAIL: u64 = 29 * 1000 * 1000;

/// For how many hours the same key makes no second mail. Resend remembers it for 24; the last one is left out, because
/// clocks differ and a call takes time. It remembers it for one team, so a key of another team makes a second mail: the
/// caller repeats only over the connection of the first call.
pub const SAFE_HOURS: u32 = 23;

/// How many mails a second. Resend takes ten calls, and a mail is two: one that sends it and one that reads its number.
pub const MOST_A_SECOND: u32 = 5;

/// The sender of one account.
pub struct ResendSender {
    host: HostHandle,
}

/// The answer to a mail that was taken.
#[derive(Debug, Deserialize)]
struct Taken {
    id: String,
}

/// A mail as Resend shows it later.
#[derive(Debug, Deserialize)]
struct Shown {
    message_id: Option<String>,
}

impl ResendSender {
    /// The sender for the account in this handle.
    #[must_use]
    pub const fn new(host: HostHandle) -> Self {
        Self { host }
    }

    fn can(&self) -> SenderDescription {
        let has_proof = reports::signing_secret(&self.host).is_some();
        let proof = CallbackProof::Signed {
            window_minutes: WINDOW_MINUTES,
        };
        SenderDescription {
            streams: vec![Stream::Service, Stream::Bulk],
            reports: if has_proof {
                REPORTS.to_vec()
            } else {
                Vec::new()
            },
            callback: has_proof.then_some(proof),
            repeats: Repeats::Safe { hours: SAFE_HOURS },
            look_up: LookUp::CannotSay,
            takes_mail_in: false,
            keeps_message_id: false,
            largest_mail: LARGEST_MAIL,
            most_a_second: Some(MOST_A_SECOND),
            most_a_day: None,
            checks_domains: true,
        }
    }

    /// The number a mail went out with. The mail is out by now, so whatever goes wrong here is no error of it.
    async fn number_of(&self, id: &str) -> Option<MessageId> {
        let shown: Shown = read(&self.host, &["emails", id], &[]).await.ok()?;
        let number = shown.message_id?;
        let bare = number.trim().trim_start_matches('<').trim_end_matches('>');
        MessageId::parse(&format!("<{bare}>")).ok()
    }

    /// Asks for the domains of the account. Nothing is sent.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        let note = match domains::verified(&self.host).await {
            Ok(domains) => domains.unwrap_or_else(|| NO_DOMAIN.to_owned()),
            Err(error) if error.code == MAY_NOT_READ => ONLY_SENDS.to_owned(),
            Err(error) => {
                if let (Failure::Halt, Some(sentence)) = (error.kind, error.person.clone()) {
                    return Ok(Verified::Refused { sentence });
                }
                return Err(error);
            }
        };
        Ok(Verified::Works { note: Some(note) })
    }
}

const NO_DOMAIN: &str =
    "The key works. No domain is verified at Resend yet, so it sends to your own address only.";
const ONLY_SENDS: &str = "The key works and may only send. With one that has full access Pinler also reads the DNS records of your domains, whether opens and links are counted there, and the number of each e-mail by which it knows the answers again.";

#[async_trait]
impl MailSender for ResendSender {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(self.can())
    }

    async fn domain(&self, _: &Call, ask: DomainAsk) -> Answer<DomainState> {
        domains::state(&self.host, &ask.domain).await
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        mail.check(&self.can())?;
        let body = body(&mail)?;
        let call = request(&self.host, Method::Post, &["emails"], &[])?;
        let call = call.header("idempotency-key", mail.key.as_str());
        let answer = hand_over(&self.host, call.json(&body)).await?;
        if !answer.is_success() {
            return Err(refused(&answer));
        }
        let taken: Option<Taken> = read_json(&answer);
        let mut made = sent(taken.as_ref().map(|one| one.id.as_str()), mail.message_id)?;
        if let Some(number) = self.number_of(made.service_id.as_str()).await {
            made.message_id = number;
        }
        Ok(made)
    }

    async fn find(&self, _: &Call, _: FindAsk) -> Answer<Found> {
        Ok(Found::CannotSay)
    }

    async fn read_callback(&self, _: &Call, request: RawRequest) -> Answer<CallbackRead> {
        reports::read(&self.host, &request)
    }
}
