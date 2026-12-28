// SPDX-License-Identifier: Apache-2.0
//! The seam over Mailgun.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_mail_sender_api::failure::{codes, failed};
use ever_pinler_mail_sender_api::{
    CallbackProof, CallbackRead, DomainAsk, DomainState, FindAsk, Found, LookUp, MailSender,
    Outgoing, RawRequest, Repeats, SenderDescription, SentMail, Stream,
};
use ever_pinler_mail_service::{ask, hand_over, read_json, sent};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::Verified;
use serde::Deserialize;

use crate::domains::{self, Standing};
use crate::refusals::NOT_THERE;
use crate::reports::{self, REPORTS, WINDOW_MINUTES};
use crate::wire::{self, hand_over_call, refused};

/// The largest mail this plugin hands over. Mailgun takes 25 MB, and in the form of the call a sign can stand as three.
pub const LARGEST_MAIL: u64 = 8 * 1000 * 1000;

const ONLY_SENDS: &str = "The key works. It may only send, so Pinler cannot show the DNS records of your domain, nor whether Mailgun adds lines of its own to your e-mails. Look at both at Mailgun.";
const MAY_NOT_LOOK: &str = "This key may not show the domain. Look at its DNS records at Mailgun, or save a key here that may read domains.";
const SWITCHED_OFF: &str = "Mailgun switched this domain off. Ask them why.";

/// The sender of one account.
pub struct MailgunSender {
    host: HostHandle,
}

/// The yes to a mail.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Taken {
    id: String,
}

impl MailgunSender {
    /// The sender for the account in this handle.
    #[must_use]
    pub const fn new(host: HostHandle) -> Self {
        Self { host }
    }

    fn can(&self) -> SenderDescription {
        let has_proof = reports::signing_key(&self.host).is_some();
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
            // Its limits belong to the plan of the account, and an answer says when one is reached.
            most_a_second: None,
            most_a_day: None,
            checks_domains: true,
        }
    }

    /// Asks how the domain of the account stands. Nothing is sent.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        let domain = wire::domain(&self.host)?;
        let standing = match domains::standing(&self.host, &domain).await {
            Ok(standing) => standing,
            Err(error) if error.code == codes::LOGIN_REFUSED => return self.may_send().await,
            Err(error) => return verdict(error),
        };
        let name = domain.as_str();
        let note = match standing {
            Some(Standing::Sends) => format!("Mailgun sends for {name}."),
            Some(Standing::Waits) => format!(
                "The key works. Mailgun has not found the DNS records of {name} yet, so it does not send for it."
            ),
            Some(Standing::SwitchedOff) => return Ok(no(SWITCHED_OFF.to_owned())),
            None => return Ok(no(NOT_THERE.to_owned())),
        };
        let line = domains::adds_a_line(&self.host, &domain).await;
        let sentences = [Some(note.as_str()), line];
        let said: Vec<&str> = sentences.into_iter().flatten().collect();
        Ok(works(said.join(" ")))
    }

    /// A key that may only send for one domain is the one Mailgun advises, and every question about the domain is refused to
    /// it as to a wrong key. A mail without anything in it tells them apart: a wrong key is refused as one, and with a
    /// right one the mail is. It has no recipient, so it can reach nobody.
    async fn may_send(&self) -> Answer<Verified> {
        let call = wire::empty_mail(&self.host)?;
        let answer = ask(&self.host, call).await?;
        if answer.is_success() {
            return Ok(works(ONLY_SENDS.to_owned()));
        }
        let error = wire::unread(&answer, self.host.now());
        if error.code == codes::MESSAGE_REFUSED {
            return Ok(works(ONLY_SENDS.to_owned()));
        }
        verdict(error)
    }
}

const fn works(note: String) -> Verified {
    Verified::Works { note: Some(note) }
}

const fn no(sentence: String) -> Verified {
    Verified::Refused { sentence }
}

/// What a person has to change is a verdict. Everything else says nothing about the account.
fn verdict(error: CallError) -> Answer<Verified> {
    match error.person.clone() {
        Some(sentence) if error.kind == Failure::Halt => Ok(no(sentence)),
        _ => Err(error),
    }
}

#[async_trait]
impl MailSender for MailgunSender {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(self.can())
    }

    async fn domain(&self, _: &Call, ask: DomainAsk) -> Answer<DomainState> {
        let state = domains::state(&self.host, &ask.domain).await;
        state.map_err(|error| {
            // The key can still be one that only sends. The connection is not stopped for a question about records.
            if error.code == codes::LOGIN_REFUSED {
                return CallError::permanent("key_may_not_read", error.log).person(MAY_NOT_LOOK);
            }
            error
        })
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        mail.check(&self.can())?;
        let ours = wire::domain(&self.host)?;
        // Mailgun would take it, and the mailboxes would count it as a forged one.
        if !domains::is_covered(mail.from.address.domain(), &ours) {
            let log = "Mailgun: the sender is outside the domain of the account";
            let refused = failed(codes::DOMAIN_NOT_VERIFIED, log);
            return Err(refused.person(domains::outside(&ours)));
        }
        let call = hand_over_call(&self.host, &mail)?;
        let answer = hand_over(&self.host, call).await?;
        if !answer.is_success() {
            return Err(refused(&answer, self.host.now()));
        }
        let taken: Taken = read_json(&answer).unwrap_or_default();
        // The answer has the id in angle brackets, the reports have it without.
        let id = taken.id.trim_matches(['<', '>']);
        sent(Some(id), mail.message_id)
    }

    async fn find(&self, _: &Call, _: FindAsk) -> Answer<Found> {
        Ok(Found::CannotSay)
    }

    async fn read_callback(&self, _: &Call, request: RawRequest) -> Answer<CallbackRead> {
        reports::read(&self.host, &request)
    }
}
