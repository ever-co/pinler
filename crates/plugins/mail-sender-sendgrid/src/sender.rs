// SPDX-License-Identifier: Apache-2.0
//! The seam over SendGrid.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Failure, Nothing};
use ever_pinler_mail_sender_api::{
    CallbackProof, CallbackRead, DomainAsk, DomainState, FindAsk, Found, LookUp, MailSender,
    Outgoing, RawRequest, Repeats, SenderDescription, SentMail, Stream,
};
use ever_pinler_mail_service::{hand_over, sent};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::Method;
use ever_pinler_plugin_api::plugin::Verified;
use serde::Deserialize;

use crate::domains;
use crate::refusals::NO_RIGHT;
use crate::reports::{self, REPORTS, WINDOW_MINUTES};
use crate::wire::{MAY_NOT_READ, body, read, refused, request};

/// The largest mail this plugin hands over. SendGrid takes 30 MB, and base64 makes a third more of what is in a mail.
pub const LARGEST_MAIL: u64 = 21 * 1000 * 1000;

/// The right a key needs for a mail.
const MAY_SEND: &str = "mail.send";

/// The sender of one account.
pub struct SendGridSender {
    host: HostHandle,
}

/// What a key may do.
#[derive(Debug, Deserialize)]
struct Rights {
    scopes: Vec<String>,
}

impl SendGridSender {
    /// The sender for the account in this handle.
    #[must_use]
    pub const fn new(host: HostHandle) -> Self {
        Self { host }
    }

    fn can(&self) -> SenderDescription {
        let has_proof = reports::verification_key(&self.host).is_some();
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
            repeats: Repeats::NotSafe,
            look_up: LookUp::CannotSay,
            takes_mail_in: false,
            keeps_message_id: false,
            largest_mail: LARGEST_MAIL,
            // It takes 10,000 calls a second, which is no limit for one sender.
            most_a_second: None,
            most_a_day: None,
            checks_domains: true,
        }
    }

    /// Asks what the key may do, and for the domains of the account. Nothing is sent. That it may send is known only from
    /// its rights: a key that may not even read those is refused.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        match self.look_around().await {
            Err(error) if error.code == MAY_NOT_READ => Ok(works(ONLY_SENDS.to_owned())),
            Err(error) => match (error.kind, error.person.clone()) {
                (Failure::Halt, Some(sentence)) => Ok(Verified::Refused { sentence }),
                _ => Err(error),
            },
            seen => seen,
        }
    }

    async fn look_around(&self) -> Answer<Verified> {
        let rights: Rights = read(&self.host, &["scopes"], &[]).await?;
        if !rights.scopes.iter().any(|right| right == MAY_SEND) {
            let sentence = NO_RIGHT.to_owned();
            return Ok(Verified::Refused { sentence });
        }
        let names = domains::verified(&self.host).await?;
        if names.is_empty() {
            return Ok(works(NO_DOMAIN.to_owned()));
        }
        Ok(works(format!("SendGrid sends for {}.", names.join(", "))))
    }
}

const fn works(note: String) -> Verified {
    Verified::Works { note: Some(note) }
}

const NO_DOMAIN: &str =
    "The key works. No domain is authenticated at SendGrid yet, so it does not send for yours.";
const ONLY_SENDS: &str = "The key works. With read access to the sender authentication Pinler also reads the DNS records of your domains.";

#[async_trait]
impl MailSender for SendGridSender {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(self.can())
    }

    async fn domain(&self, _: &Call, ask: DomainAsk) -> Answer<DomainState> {
        domains::state(&self.host, &ask.domain).await
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        mail.check(&self.can())?;
        let body = body(&mail)?;
        let call = request(&self.host, Method::Post, &["mail", "send"], &[])?;
        let answer = hand_over(&self.host, call.json(&body)).await?;
        if !answer.is_success() {
            return Err(refused(&answer));
        }
        // The body of a yes is empty. The id stands in a header.
        sent(answer.header("x-message-id"), mail.message_id)
    }

    async fn find(&self, _: &Call, _: FindAsk) -> Answer<Found> {
        Ok(Found::CannotSay)
    }

    async fn read_callback(&self, _: &Call, request: RawRequest) -> Answer<CallbackRead> {
        reports::read(&self.host, &request)
    }
}
