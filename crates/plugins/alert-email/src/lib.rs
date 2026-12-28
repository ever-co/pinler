// SPDX-License-Identifier: Apache-2.0
//! Alerts by mail.
//!
//! The channel `email` sends each alert as one message to the addresses of `PINLER_ALERT_EMAIL_TO`, with the sender of
//! the installation for alerts (`PINLER_ALERT_EMAIL_SMTP_URL` and `PINLER_ALERT_EMAIL_FROM`, or else the mail of
//! signing in), which the mail provider holds. The message id comes from the id of the alert, so a mail program shows a
//! repeat as one message. A recipient the mail server refuses while it takes the others is told by its place in
//! `PINLER_ALERT_EMAIL_TO`. With `PINLER_PUBLIC_URL`, or else `PINLER_AUTH_URL`, the message links to the project; without
//! either it names the project and the run.

mod text;

use std::sync::Arc;

use ever_pinler_alert_sink_api::failure::codes;
use ever_pinler_alert_sink_api::{AlertDelivery, AlertSink, Receipt, SinkAbout};
use ever_pinler_alert_text::origin;
use ever_pinler_core::async_trait;
use ever_pinler_core::capability::Capability;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_api::{Address, Header, Mail, Message, MessageId, SenderName};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The addresses that receive alerts, separated by commas.
pub const TO: &str = "PINLER_ALERT_EMAIL_TO";

/// The id rules give the channel.
pub const ID: &str = "email";

const NO_RECIPIENTS: &str =
    "Set PINLER_ALERT_EMAIL_TO to one or more comma-separated email addresses.";
const NO_SENDER: &str = "Set PINLER_ALERT_EMAIL_SMTP_URL and PINLER_ALERT_EMAIL_FROM, or the sign-in mail settings, to email research alerts.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlertEmail;

#[async_trait]
impl Plugin for AlertEmail {
    fn manifest(&self) -> Manifest {
        let [public_url, auth_url] = origin::variables();
        Manifest::plugin(
            PluginId::from_static("ever.alerts.email"),
            "Email alerts",
            "Sends each alert of a project to the addresses the operator set, with the mail of the installation.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn AlertSink>()
        .uses::<dyn Mail>()
        .capability(Capability::Mail)
        .env(EnvVar::optional(TO, "Comma-separated addresses that receive research alerts by email."))
        .env(public_url)
        .env(auth_url)
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn AlertSink>(|host| Ok(Arc::new(EmailSink::new(host))));
    }
}

/// What the operator set, read once.
struct Settings {
    to: Vec<Address>,
    origin: Option<String>,
}

fn settings(host: &HostHandle) -> Result<Settings, &'static str> {
    let env = host.env();
    let listed = env.get(TO).unwrap_or_default().split(',').map(str::trim);
    let to = listed.filter(|one| !one.is_empty()).map(Address::parse);
    let to = to
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| NO_RECIPIENTS)?;
    if to.is_empty() {
        return Err(NO_RECIPIENTS);
    }
    let origin = origin::web(env)?;
    Ok(Settings { to, origin })
}

/// Nothing goes out until the operator changes the settings.
fn halt(sentence: &str) -> CallError {
    CallError::halt(codes::SETTINGS, sentence.to_owned()).person(sentence)
}

/// What the mail provider said, as an answer of a channel. A message whose answer was lost may go again: its id is the
/// same, so a mail program shows one.
fn not_sent(error: &CallError) -> CallError {
    let log = format!(
        "the mail server did not accept the research alert: {}",
        error.code
    );
    match error.kind {
        Failure::Retry => CallError::retry(codes::BUSY, log),
        Failure::Halt => CallError::halt(codes::SETTINGS, log),
        Failure::Permanent if error.code == "outcome_unknown" => {
            CallError::retry(codes::NO_ANSWER, log)
        }
        Failure::Permanent => CallError::permanent(codes::REFUSED, log),
    }
}

/// The refused recipients by their place in the setting, because an address belongs in no log.
fn places(to: &[Address], refused: &[Address]) -> Vec<String> {
    let named = (1..).zip(to).filter(|(_, one)| refused.contains(one));
    named
        .map(|(place, _)| format!("recipient {place} of {TO}"))
        .collect()
}

struct EmailSink {
    host: HostHandle,
    settings: Result<Settings, &'static str>,
}

impl EmailSink {
    fn new(host: HostHandle) -> Self {
        let settings = settings(&host);
        Self { host, settings }
    }

    fn mail(&self) -> Answer<Arc<dyn Mail>> {
        self.host
            .contract::<dyn Mail>()
            .map_err(|_| halt(NO_SENDER))
    }
}

#[async_trait]
impl AlertSink for EmailSink {
    async fn deliver(&self, call: &Call, delivery: AlertDelivery) -> Answer<Receipt> {
        delivery.check()?;
        let settings = self.settings.as_ref().map_err(|sentence| halt(sentence))?;
        if call.deadline <= self.host.now() {
            let log = "the caller stopped waiting before anything was sent";
            return Err(CallError::retry(codes::DEADLINE_PASSED, log));
        }
        let event = &delivery.event;
        let id = MessageId::new(&event.id.to_string(), "research-alerts.pinler")
            .map_err(|error| CallError::permanent(codes::MALFORMED, error.to_string()))?;
        let message = Message {
            sender: SenderName::ALERTS,
            to: settings.to.clone(),
            subject: text::subject(event),
            text: text::body(event, settings.origin.as_deref()),
            html: None,
            message_id: Some(id),
            headers: vec![Header::auto_generated()],
        };
        let sent = self.mail()?.send(call, message).await;
        let sent = sent.map_err(|error| not_sent(&error))?;
        Ok(Receipt {
            refused: places(&settings.to, &sent.rejected),
        })
    }

    async fn about(&self, _: &Call, _: Nothing) -> Answer<SinkAbout> {
        Ok(SinkAbout {
            id: ID.to_owned(),
            name: "Email".to_owned(),
        })
    }

    async fn check_settings(&self, call: &Call, _: Nothing) -> Answer<Nothing> {
        self.settings.as_ref().map_err(|sentence| halt(sentence))?;
        let senders = self.mail()?.senders(call, Nothing {}).await?;
        let alerts = senders
            .into_iter()
            .find(|one| one.name == SenderName::ALERTS);
        match alerts {
            Some(state) if state.ready => Ok(Nothing {}),
            Some(state) => Err(halt(state.problem.as_deref().unwrap_or(NO_SENDER))),
            None => Err(halt(NO_SENDER)),
        }
    }
}
