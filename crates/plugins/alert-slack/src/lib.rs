// SPDX-License-Identifier: Apache-2.0
//! Alerts into a Slack channel.
//!
//! The channel `slack` posts each alert as one message to the incoming webhook of `PINLER_ALERT_SLACK_WEBHOOK_URL`, with
//! links to the project when the origin of the web workspace is set. Whoever knows that address can post into the
//! channel, so it is a secret: no error and no log holds it, nor the host in it. A webhook that asks for a wait of up to
//! three seconds gets it once; every other failure is told, and the worker tries again where that makes sense. Slack
//! gives such a message no id, so an alert whose answer was lost can show twice in the channel.

mod message;

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_alert_sink_api::failure::{ANSWER_SECONDS, codes};
use ever_pinler_alert_sink_api::{AlertDelivery, AlertSink, Receipt, SinkAbout};
use ever_pinler_alert_text::chat::{self, Refusal};
use ever_pinler_alert_text::origin;
use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, HttpStream, Method};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use serde_json::{Value, json};
use url::Url;

/// The incoming webhook of the channel.
pub const WEBHOOK_URL: &str = "PINLER_ALERT_SLACK_WEBHOOK_URL";

/// The id rules give the channel.
pub const ID: &str = "slack";

const SERVICE: &str = "Slack";
const NO_WEBHOOK: &str =
    "Set PINLER_ALERT_SLACK_WEBHOOK_URL to the HTTPS address of a Slack incoming webhook.";
/// The longest answer that is read. Slack says why it refused in one word.
const LONGEST_ANSWER: u64 = 64 * 1024;
/// The longest word of a refusal.
const LONGEST_REASON: usize = 64;

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlertSlack;

#[async_trait]
impl Plugin for AlertSlack {
    fn manifest(&self) -> Manifest {
        let [public_url, auth_url] = origin::variables();
        Manifest::plugin(
            PluginId::from_static("ever.alerts.slack"),
            "Slack alerts",
            "Posts each alert of a project into one Slack channel, through the incoming webhook the operator set.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn AlertSink>()
        .capability(Capability::Secrets(vec![WEBHOOK_URL.to_owned()]))
        .capability(Capability::Http(vec![HostRule::InSetting(
            WEBHOOK_URL.to_owned(),
        )]))
        .env(
            EnvVar::optional(
                WEBHOOK_URL,
                "The incoming webhook of the Slack channel that receives research alerts.",
            )
            .secret(),
        )
        .env(public_url)
        .env(auth_url)
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn AlertSink>(|host| Ok(Arc::new(SlackSink::new(host))));
    }
}

/// What the operator set, read once.
struct Settings {
    webhook: Url,
    origin: Option<String>,
}

fn settings(host: &HostHandle) -> Result<Settings, &'static str> {
    let env = host.env();
    let webhook = env
        .secret(WEBHOOK_URL)
        .and_then(|secret| webhook_of(secret.reveal()));
    Ok(Settings {
        webhook: webhook.ok_or(NO_WEBHOOK)?,
        origin: origin::web(env)?,
    })
}

fn webhook_of(text: &str) -> Option<Url> {
    let url = Url::parse(text).ok()?;
    let has_credentials = !url.username().is_empty() || url.password().is_some();
    (url.scheme() == "https" && !has_credentials).then_some(url)
}

/// Nothing goes out until the operator changes the settings.
fn halt(sentence: &str) -> CallError {
    CallError::halt(codes::SETTINGS, sentence.to_owned()).person(sentence)
}

struct SlackSink {
    host: HostHandle,
    settings: Result<Settings, &'static str>,
}

impl SlackSink {
    fn new(host: HostHandle) -> Self {
        let settings = settings(&host);
        Self { host, settings }
    }

    /// How long the caller still waits.
    fn left(&self, call: &Call) -> Answer<Duration> {
        let left = Duration::try_from(call.deadline - self.host.now()).unwrap_or_default();
        if left.is_zero() {
            return Err(chat::too_late());
        }
        Ok(left.min(Duration::from_secs(ANSWER_SECONDS)))
    }

    /// Posts once. The answer is a refusal unless Slack took the message.
    async fn post(&self, webhook: &Url, body: &Value, left: Duration) -> Answer<Option<Refusal>> {
        let options = CallOptions {
            timeout_ms: u64::try_from(left.as_millis()).unwrap_or(u64::MAX),
            max_bytes: LONGEST_ANSWER,
            ..CallOptions::default()
        };
        let request = HttpRequest::new(Method::Post, webhook.clone());
        let request = request.json(body).options(options);
        let answer = self.host.http()?.open(request).await;
        let answer = answer.map_err(|error| chat::unreachable(SERVICE, &error))?;
        if (200..300).contains(&answer.status) {
            return Ok(None);
        }
        Ok(Some(refusal(answer).await))
    }
}

/// What Slack said when it did not take the message. An answer that cannot be read is a refusal without a reason.
async fn refusal(answer: HttpStream) -> Refusal {
    let status = answer.status;
    let wait_seconds = answer.header("retry-after").and_then(seconds);
    let body = answer.collect().await.ok();
    let reason = body.and_then(|answer| word(answer.text().trim()));
    Refusal {
        status,
        wait_seconds,
        reason,
    }
}

/// The seconds of a `Retry-After` header. A date or a fraction is no number of seconds Slack sends.
fn seconds(header: &str) -> Option<u64> {
    let header = header.trim();
    let is_number = header.len() <= 6 && header.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| header.parse().ok()).flatten()
}

/// The word Slack refuses with, such as `channel_not_found`. Anything else may hold the address, so it is left out.
fn word(reply: &str) -> Option<String> {
    let is_word = !reply.is_empty()
        && reply.len() <= LONGEST_REASON
        && reply
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_');
    is_word.then(|| reply.to_owned())
}

#[async_trait]
impl AlertSink for SlackSink {
    async fn deliver(&self, call: &Call, delivery: AlertDelivery) -> Answer<Receipt> {
        delivery.check()?;
        let settings = self.settings.as_ref().map_err(|sentence| halt(sentence))?;
        let left = self.left(call)?;
        let text = message::text(&delivery.event, settings.origin.as_deref());
        let body = json!({ "text": text });
        let Some(refused) = self.post(&settings.webhook, &body, left).await? else {
            return Ok(Receipt::default());
        };
        let Some(wait) = refused.short_wait(left) else {
            return Err(refused.failed(SERVICE));
        };
        tokio::time::sleep(wait).await;
        let left = left.saturating_sub(wait);
        match self.post(&settings.webhook, &body, left).await? {
            None => Ok(Receipt::default()),
            Some(refused) => Err(refused.failed(SERVICE)),
        }
    }

    async fn about(&self, _: &Call, _: Nothing) -> Answer<SinkAbout> {
        Ok(SinkAbout {
            id: ID.to_owned(),
            name: "Slack channel".to_owned(),
        })
    }

    async fn check_settings(&self, _: &Call, _: Nothing) -> Answer<Nothing> {
        self.settings.as_ref().map_err(|sentence| halt(sentence))?;
        Ok(Nothing {})
    }
}
