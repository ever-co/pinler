// SPDX-License-Identifier: Apache-2.0
//! The seam over Postmark.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Failure, Nothing};
use ever_pinler_mail_sender_api::{
    CallbackProof, CallbackRead, DomainAsk, DomainState, FindAsk, Found, LookUp, MailSender,
    Outgoing, RawRequest, Repeats, SenderDescription, SentMail, Stream,
};
use ever_pinler_mail_service::{ask, filled, hand_over, read_json, sent};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::Method;
use ever_pinler_plugin_api::plugin::Verified;
use serde::Deserialize;

use crate::reports::{self, REPORTS};
use crate::wire::{Token, body, request, stream_name, unread, verdict};
use crate::{domains, fields};

/// The largest mail Postmark takes, with everything in it.
pub const LARGEST_MAIL: u64 = 10 * 1000 * 1000;

/// The longest name of a server that is shown.
const LONGEST_NAME: usize = 80;

/// The sender of one account.
pub struct PostmarkSender {
    host: HostHandle,
}

/// What Postmark says of the server of a token.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Server {
    name: String,
    #[serde(default)]
    delivery_type: String,
}

/// What Postmark says of a stream.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct StreamThere {
    subscription_management_configuration: WayOut,
}

/// Who writes the way out into the mails of a stream.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct WayOut {
    unsubscribe_handling_type: String,
}

impl PostmarkSender {
    /// The sender for the account in this handle.
    #[must_use]
    pub const fn new(host: HostHandle) -> Self {
        Self { host }
    }

    fn can(&self) -> SenderDescription {
        let host = &self.host;
        let has_proof = reports::proof(host).is_some();
        SenderDescription {
            streams: vec![Stream::Service, Stream::Bulk],
            reports: if has_proof {
                REPORTS.to_vec()
            } else {
                Vec::new()
            },
            callback: has_proof.then_some(CallbackProof::SharedSecret),
            repeats: Repeats::NotSafe,
            // Postmark has a search by our key. How soon it knows a mail stands nowhere, and an account may keep nothing
            // to search in, so its "nothing found" is no "not sent" until a real account has shown both.
            look_up: LookUp::CannotSay,
            takes_mail_in: false,
            keeps_message_id: false,
            largest_mail: LARGEST_MAIL,
            most_a_second: None,
            most_a_day: None,
            checks_domains: filled(host, fields::ACCOUNT_TOKEN).is_some(),
        }
    }

    /// Asks for the server of the token and for its stream for mails to many. Nothing is sent.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        let asked = request(&self.host, Token::Server, Method::Get, &["server"], &[])?;
        let answer = ask(&self.host, asked).await?;
        let server: Option<Server> = read_json(&answer).filter(|_| answer.is_success());
        let Some(server) = server else {
            let error = unread(&answer);
            if let (Failure::Halt, Some(sentence)) = (error.kind, error.person.clone()) {
                return Ok(Verified::Refused { sentence });
            }
            return Err(error);
        };
        let name = shown(&server.name);
        if server.delivery_type == "Sandbox" {
            let sentence = format!(
                "{name} is a sandbox at Postmark: it takes e-mails and delivers none. Make a live server there and save its token here."
            );
            return Ok(Verified::Refused { sentence });
        }
        let mut note = format!("The token belongs to the server {name}.");
        if self.adds_its_own_way_out().await {
            note.push_str(ADDS_A_LINE);
        }
        Ok(Verified::Works { note: Some(note) })
    }

    /// Whether Postmark writes a line of its own under the mails to many. It cannot be switched off in a call, only for a
    /// stream, so the person has to know. Without an answer nothing is said about it.
    async fn adds_its_own_way_out(&self) -> bool {
        let name = stream_name(&self.host, Stream::Bulk);
        let path = ["message-streams", name];
        let Ok(asked) = request(&self.host, Token::Server, Method::Get, &path, &[]) else {
            return false;
        };
        let Ok(answer) = ask(&self.host, asked).await else {
            return false;
        };
        let stream: Option<StreamThere> = read_json(&answer).filter(|_| answer.is_success());
        let way_out = stream
            .unwrap_or_default()
            .subscription_management_configuration;
        way_out.unsubscribe_handling_type == "Postmark"
    }
}

const ADDS_A_LINE: &str = " Postmark adds its own line to unsubscribe under your newsletters. Yours has one already: ask Postmark to leave this to you.";

/// The name of a server as a person may read it.
fn shown(name: &str) -> String {
    let is_shown = |sign: &char| !sign.is_control();
    name.chars().filter(is_shown).take(LONGEST_NAME).collect()
}

#[async_trait]
impl MailSender for PostmarkSender {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(self.can())
    }

    async fn domain(&self, _: &Call, ask: DomainAsk) -> Answer<DomainState> {
        if filled(&self.host, fields::ACCOUNT_TOKEN).is_none() {
            return Ok(DomainState {
                verified: true,
                records: Vec::new(),
                note: None,
            });
        }
        domains::state(&self.host, &ask.domain).await
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        mail.check(&self.can())?;
        let body = body(&mail, stream_name(&self.host, mail.stream))?;
        let call = request(&self.host, Token::Server, Method::Post, &["email"], &[])?;
        let answer = hand_over(&self.host, call.json(&body)).await?;
        let said = verdict(&answer)?;
        sent(said.message_id.as_deref(), mail.message_id)
    }

    async fn find(&self, _: &Call, _: FindAsk) -> Answer<Found> {
        Ok(Found::CannotSay)
    }

    async fn read_callback(&self, _: &Call, request: RawRequest) -> Answer<CallbackRead> {
        reports::read(&self.host, &request)
    }
}
