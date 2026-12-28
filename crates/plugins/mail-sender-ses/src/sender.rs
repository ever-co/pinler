// SPDX-License-Identifier: Apache-2.0
//! The seam over Amazon SES.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Failure, Nothing};
use ever_pinler_mail_api::MessageId;
use ever_pinler_mail_sender_api::{
    CallbackProof, CallbackRead, DomainAsk, DomainState, FindAsk, Found, LookUp, MailSender,
    Outgoing, RawRequest, Repeats, SenderDescription, SentMail, Stream,
};
use ever_pinler_mail_service::{hand_over, largest_whole_mail, read_json, sent, whole_mail};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::Method;
use ever_pinler_plugin_api::plugin::Verified;
use serde::Deserialize;

use crate::certificates::Certificates;
use crate::refusals::{REFUSALS, SANDBOX};
use crate::reports::{self, REPORTS};
use crate::topic::{KEEP_TRYING, WINDOW_MINUTES};
use crate::wire::{MAY_NOT_READ, body, read, refused, request};
use crate::{account, domains};

/// The sender of one account.
pub(crate) struct SesSender {
    host: HostHandle,
    certificates: Arc<Certificates>,
}

/// The answer to a mail that was taken.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Taken {
    message_id: String,
}

/// The state of an account
/// (<https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_GetAccount.html>).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct State {
    production_access_enabled: bool,
    sending_enabled: bool,
    enforcement_status: String,
    send_quota: Quota,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Quota {
    /// Below zero for an account without a limit.
    #[serde(rename = "Max24HourSend")]
    a_day: f64,
    #[serde(rename = "MaxSendRate")]
    a_second: f64,
}

const STANDS_STILL: &str =
    "Amazon does not let this account send. Look at its state in the console of Amazon SES.";
const MAY_NOT_LOOK: &str = "Amazon knows this key. Whether it may send shows with the first e-mail. With the rights ses:GetAccount and ses:GetEmailIdentity Pinler also reads the state of your account and the DNS records of your domains.";

impl SesSender {
    /// The sender for the account in this handle.
    pub(crate) const fn new(host: HostHandle, certificates: Arc<Certificates>) -> Self {
        Self { host, certificates }
    }

    fn can(&self) -> SenderDescription {
        let topic = account::topic(&self.host).ok().flatten();
        let proof = CallbackProof::Signed {
            window_minutes: WINDOW_MINUTES,
        };
        SenderDescription {
            streams: vec![Stream::Service, Stream::Bulk],
            reports: if topic.is_some() {
                REPORTS.to_vec()
            } else {
                Vec::new()
            },
            callback: topic.map(|_| proof),
            repeats: Repeats::NotSafe,
            look_up: LookUp::CannotSay,
            takes_mail_in: false,
            keeps_message_id: false,
            largest_mail: largest_whole_mail(),
            // The pace is one of the account. The check of the account tells it to the person.
            most_a_second: None,
            most_a_day: None,
            checks_domains: true,
        }
    }

    /// The number SES gives a mail with this id.
    fn number_of(&self, id: &str) -> Option<MessageId> {
        let region = account::read(&self.host).ok()?.region;
        MessageId::new(id, &region.number_domain()).ok()
    }

    /// Asks for the state of the account. Nothing is sent.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        let works = |note: &str| {
            let has_topic = account::topic(&self.host).is_ok_and(|topic| topic.is_some());
            let sentences = [Some(note), has_topic.then_some(KEEP_TRYING)];
            let said: Vec<&str> = sentences.into_iter().flatten().collect();
            Verified::Works {
                note: Some(said.join(" ")),
            }
        };
        let refused = |sentence: String| Verified::Refused { sentence };
        match read::<State>(&self.host, &["account"]).await {
            Ok(state) => {
                let state = state.unwrap_or_default();
                if !state.sending_enabled || state.enforcement_status == "SHUTDOWN" {
                    return Ok(refused(STANDS_STILL.to_owned()));
                }
                Ok(works(&state.note()))
            }
            Err(error) if error.code == MAY_NOT_READ => Ok(works(MAY_NOT_LOOK)),
            Err(error) => match (error.kind, error.person.clone()) {
                (Failure::Halt, Some(sentence)) => Ok(refused(sentence)),
                _ => Err(error),
            },
        }
    }
}

impl State {
    fn note(&self) -> String {
        if !self.production_access_enabled {
            return format!("The key works. {SANDBOX}");
        }
        let quota = self.send_quota.words();
        if self.enforcement_status == "PROBATION" {
            return format!("{quota} The account is under review there.");
        }
        quota
    }
}

impl Quota {
    fn words(&self) -> String {
        let service = REFUSALS.service;
        let a_second = self.a_second;
        if self.a_day < 0.0 {
            return format!("{service} sends up to {a_second:.0} e-mails a second for you.");
        }
        let a_day = self.a_day;
        format!(
            "{service} sends up to {a_day:.0} e-mails a day and {a_second:.0} a second for you."
        )
    }
}

#[async_trait]
impl MailSender for SesSender {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(self.can())
    }

    async fn domain(&self, _: &Call, ask: DomainAsk) -> Answer<DomainState> {
        domains::state(&self.host, &ask.domain).await
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        mail.check(&self.can())?;
        let bytes = whole_mail(REFUSALS.service, &mail, &[], self.host.now())?;
        let body = body(&self.host, &mail, &bytes);
        let call = request(&self.host, Method::Post, &["outbound-emails"], Some(&body))?;
        let answer = hand_over(&self.host, call).await?;
        if !answer.is_success() {
            return Err(refused(&answer, &mail));
        }
        let taken: Option<Taken> = read_json(&answer);
        let id = taken.as_ref().map(|one| one.message_id.as_str());
        let mut made = sent(id, mail.message_id)?;
        if let Some(number) = self.number_of(made.service_id.as_str()) {
            made.message_id = number;
        }
        Ok(made)
    }

    async fn find(&self, _: &Call, _: FindAsk) -> Answer<Found> {
        Ok(Found::CannotSay)
    }

    async fn read_callback(&self, _: &Call, request: RawRequest) -> Answer<CallbackRead> {
        reports::read(&self.host, &self.certificates, &request).await
    }
}
