// SPDX-License-Identifier: Apache-2.0
//! Alerts by webhook.
//!
//! The channel `webhook` posts each alert, as the bytes of its event, to the address of `PINLER_ALERT_WEBHOOK_URL`,
//! signed with the secret of `PINLER_ALERT_WEBHOOK_SECRET` the way every webhook of Pinler is signed. The signed
//! webhooks of the installation send it; the id of the delivery is the id of the alert, so the other end knows a repeat.
//! A 2xx is delivered; 408, 429 and 5xx are worth a later try; any other answer is final.

use std::sync::Arc;

use ever_pinler_alert_sink_api::failure::codes;
use ever_pinler_alert_sink_api::{AlertDelivery, AlertSink, Receipt, SinkAbout};
use ever_pinler_core::async_trait;
use ever_pinler_core::capability::Capability;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_webhook_delivery_api::{
    Delivery, DeliveryId, EventName, WebhookDelivery, WebhookSecret,
};
use url::Url;

/// Where alerts go.
pub const URL: &str = "PINLER_ALERT_WEBHOOK_URL";
/// The secret every alert is signed with.
pub const SECRET: &str = "PINLER_ALERT_WEBHOOK_SECRET";

/// The id rules give the channel.
pub const ID: &str = "webhook";
/// The name of the event the other end receives.
pub const EVENT: &str = "research.alert";

const NO_URL: &str =
    "Set PINLER_ALERT_WEBHOOK_URL to the https address that receives research alerts.";
const NO_SECRET: &str =
    "Set PINLER_ALERT_WEBHOOK_SECRET to the secret research alerts are signed with.";
const NO_WEBHOOKS: &str =
    "Research alerts by webhook need the signed webhooks of the installation.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlertWebhook;

#[async_trait]
impl Plugin for AlertWebhook {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.alerts.webhook"),
            "Webhook alerts",
            "Posts each alert of a project, signed, to the address the operator set.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn AlertSink>()
        .uses::<dyn WebhookDelivery>()
        .capability(Capability::Secrets(vec![SECRET.to_owned()]))
        .env(EnvVar::optional(
            URL,
            "The address that receives research alerts by webhook.",
        ))
        .env(
            EnvVar::optional(
                SECRET,
                "The secret research alerts by webhook are signed with, whsec_ and a key.",
            )
            .secret(),
        )
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn AlertSink>(|host| Ok(Arc::new(WebhookSink::new(host))));
    }
}

/// What the operator set, read once.
struct Settings {
    url: Url,
    secret: WebhookSecret,
}

fn settings(host: &HostHandle) -> Result<Settings, &'static str> {
    let env = host.env();
    let url = env.get(URL).and_then(|text| Url::parse(text.trim()).ok());
    let url = url
        .filter(|url| matches!(url.scheme(), "https" | "http"))
        .ok_or(NO_URL)?;
    let secret = env
        .secret(SECRET)
        .map(|secret| WebhookSecret::parse(secret.reveal().trim()));
    let secret = secret.and_then(Result::ok).ok_or(NO_SECRET)?;
    Ok(Settings { url, secret })
}

/// Nothing goes out until the operator changes the settings.
fn halt(sentence: &str) -> CallError {
    CallError::halt(codes::SETTINGS, sentence.to_owned()).person(sentence)
}

/// What the other end answered, as an answer of a channel.
fn answered(status: u16) -> Answer<Receipt> {
    let log = format!("the address of research alerts answered {status}");
    match status {
        200..=299 => Ok(Receipt::default()),
        408 | 429 | 500..=599 => Err(CallError::retry(codes::BUSY, log)),
        _ => Err(CallError::permanent(codes::REFUSED, log)),
    }
}

/// No answer at all, as an answer of a channel.
fn not_sent(error: &CallError) -> CallError {
    let log = format!("the research alert was not sent: {}", error.code);
    match error.kind {
        Failure::Retry => CallError::retry(codes::NO_ANSWER, log),
        Failure::Halt => CallError::halt(codes::SETTINGS, log),
        Failure::Permanent => CallError::permanent(codes::REFUSED, log),
    }
}

struct WebhookSink {
    host: HostHandle,
    settings: Result<Settings, &'static str>,
}

impl WebhookSink {
    fn new(host: HostHandle) -> Self {
        let settings = settings(&host);
        Self { host, settings }
    }

    fn webhooks(&self) -> Answer<Arc<dyn WebhookDelivery>> {
        self.host
            .contract::<dyn WebhookDelivery>()
            .map_err(|_| halt(NO_WEBHOOKS))
    }
}

#[async_trait]
impl AlertSink for WebhookSink {
    async fn deliver(&self, call: &Call, delivery: AlertDelivery) -> Answer<Receipt> {
        delivery.check()?;
        let settings = self.settings.as_ref().map_err(|sentence| halt(sentence))?;
        let now = self.host.now();
        if call.deadline <= now {
            let log = "the caller stopped waiting before anything was sent";
            return Err(CallError::retry(codes::DEADLINE_PASSED, log));
        }
        let malformed = |log: String| CallError::permanent(codes::MALFORMED, log);
        let id = DeliveryId::new(delivery.event.id.to_string())
            .map_err(|error| malformed(error.to_string()))?;
        let event = EventName::new(EVENT).map_err(|error| malformed(error.to_string()))?;
        let url = settings.url.clone();
        let signed = Delivery::sign(id, event, url, delivery.bytes, &settings.secret, now)
            .map_err(|error| malformed(error.to_string()))?;
        let answer = self.webhooks()?.deliver(call, signed).await;
        answered(answer.map_err(|error| not_sent(&error))?.status)
    }

    async fn about(&self, _: &Call, _: Nothing) -> Answer<SinkAbout> {
        Ok(SinkAbout {
            id: ID.to_owned(),
            name: "Webhook".to_owned(),
        })
    }

    async fn check_settings(&self, _: &Call, _: Nothing) -> Answer<Nothing> {
        self.settings.as_ref().map_err(|sentence| halt(sentence))?;
        self.webhooks()?;
        Ok(Nothing {})
    }
}
