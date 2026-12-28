// SPDX-License-Identifier: Apache-2.0
//! Alerts into a Telegram chat.
//!
//! The channel `telegram` sends each alert as one plain message to the chat of `PINLER_ALERT_TELEGRAM_CHAT_ID`, from the
//! bot of `PINLER_ALERT_TELEGRAM_BOT_TOKEN`. Telegram reads no markup in it and shows no preview of its links. The token
//! stands in the address of every request, and Telegram repeats it in some of its answers, so it is taken out of
//! whatever is told about a failure. A bot that has to wait up to three seconds waits once; every other failure is told,
//! and the worker tries again where that makes sense. Telegram gives a message no id of the sender, so an alert whose
//! answer was lost can show twice in the chat.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_alert_sink_api::failure::{ANSWER_SECONDS, codes};
use ever_pinler_alert_sink_api::{AlertDelivery, AlertEvent, AlertSink, Receipt, SinkAbout};
use ever_pinler_alert_text::chat::{self, Refusal};
use ever_pinler_alert_text::{AlertText, origin};
use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, Method};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use serde_json::{Value, json};
use url::Url;

/// The bot that sends the messages.
pub const BOT_TOKEN: &str = "PINLER_ALERT_TELEGRAM_BOT_TOKEN";
/// The chat that receives them.
pub const CHAT_ID: &str = "PINLER_ALERT_TELEGRAM_CHAT_ID";

/// The id rules give the channel.
pub const ID: &str = "telegram";

const HOST: &str = "api.telegram.org";
const SERVICE: &str = "Telegram";
const NO_TOKEN: &str = "Set PINLER_ALERT_TELEGRAM_BOT_TOKEN to send research alerts to Telegram.";
const NO_CHAT: &str = "Set PINLER_ALERT_TELEGRAM_CHAT_ID to send research alerts to Telegram.";
/// The longest answer that is read.
const LONGEST_ANSWER: u64 = 64 * 1024;
/// How much of the reason of Telegram is told.
const LONGEST_REASON: usize = 200;

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlertTelegram;

#[async_trait]
impl Plugin for AlertTelegram {
    fn manifest(&self) -> Manifest {
        let [public_url, auth_url] = origin::variables();
        Manifest::plugin(
            PluginId::from_static("ever.alerts.telegram"),
            "Telegram alerts",
            "Sends each alert of a project as a plain message to one Telegram chat, from the bot the operator set.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn AlertSink>()
        .capability(Capability::Secrets(vec![BOT_TOKEN.to_owned()]))
        .capability(Capability::Http(vec![HostRule::Named(HOST.to_owned())]))
        .env(
            EnvVar::optional(BOT_TOKEN, "The Telegram bot that sends research alerts.").secret(),
        )
        .env(EnvVar::optional(
            CHAT_ID,
            "The Telegram chat that receives research alerts: its number, or @ and the name of a public channel.",
        ))
        .env(public_url)
        .env(auth_url)
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn AlertSink>(|host| Ok(Arc::new(TelegramSink::new(host))));
    }
}

/// What the operator set, read once.
struct Settings {
    token: Secret,
    address: Url,
    chat: String,
    origin: Option<String>,
}

fn settings(host: &HostHandle) -> Result<Settings, &'static str> {
    let env = host.env();
    let token = env
        .secret(BOT_TOKEN)
        .filter(|token| is_token(token.reveal()));
    let token = token.ok_or(NO_TOKEN)?.clone();
    let address = format!("https://{HOST}/bot{}/sendMessage", token.reveal());
    let chat = env.get(CHAT_ID).filter(|chat| is_chat(chat));
    Ok(Settings {
        address: Url::parse(&address).map_err(|_| NO_TOKEN)?,
        token,
        chat: chat.ok_or(NO_CHAT)?.to_owned(),
        origin: origin::web(env)?,
    })
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// A number, a colon, and letters, digits, dashes and underscores.
fn is_token(text: &str) -> bool {
    let Some((number, key)) = text.split_once(':') else {
        return false;
    };
    let is_number = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    let is_key = !key.is_empty() && key.bytes().all(|byte| is_word(byte) || byte == b'-');
    is_number && is_key
}

/// The number of a chat, which is negative for a group, or the name of a public channel after an at sign.
fn is_chat(text: &str) -> bool {
    if let Some(name) = text.strip_prefix('@') {
        return !name.is_empty() && name.bytes().all(is_word);
    }
    let number = text.strip_prefix('-').unwrap_or(text);
    !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
}

/// The message, in plain words.
fn text(event: &AlertEvent, origin: Option<&str>) -> String {
    let words = AlertText::of(event, origin);
    let leads = words.leads(|link| format!("{}: {}", link.label, link.url));
    let mut lines = vec![format!("{}.", words.headline), words.observed];
    lines.extend(words.details);
    lines.extend(leads);
    lines.join("\n")
}

/// Nothing goes out until the operator changes the settings.
fn halt(sentence: &str) -> CallError {
    CallError::halt(codes::SETTINGS, sentence.to_owned()).person(sentence)
}

struct TelegramSink {
    host: HostHandle,
    settings: Result<Settings, &'static str>,
}

impl TelegramSink {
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

    /// Sends once. The answer is a refusal unless Telegram says that it took the message.
    async fn send(&self, to: &Settings, body: &Value, left: Duration) -> Answer<Option<Refusal>> {
        let options = CallOptions {
            timeout_ms: u64::try_from(left.as_millis()).unwrap_or(u64::MAX),
            max_bytes: LONGEST_ANSWER,
            ..CallOptions::default()
        };
        let request = HttpRequest::new(Method::Post, to.address.clone());
        let request = request.json(body).options(options);
        let answer = self.host.http()?.send(request).await;
        let answer = answer.map_err(|error| chat::unreachable(SERVICE, &error))?;
        let reply: Value = serde_json::from_slice(&answer.body.0).unwrap_or_default();
        if answer.is_success() && reply["ok"] == Value::Bool(true) {
            return Ok(None);
        }
        let reason = reply["description"].as_str();
        Ok(Some(Refusal {
            status: answer.status,
            wait_seconds: reply["parameters"]["retry_after"].as_u64(),
            reason: reason.map(|reason| told(reason, &to.token)),
        }))
    }
}

/// The reason of Telegram for the log: without the token, on one line, and no longer than a line is.
fn told(reason: &str, token: &Secret) -> String {
    let reason = reason.replace(token.reveal(), "[redacted]");
    let on_one_line = reason.chars().map(|letter| {
        if letter.is_ascii_control() {
            ' '
        } else {
            letter
        }
    });
    on_one_line.take(LONGEST_REASON).collect()
}

#[async_trait]
impl AlertSink for TelegramSink {
    async fn deliver(&self, call: &Call, delivery: AlertDelivery) -> Answer<Receipt> {
        delivery.check()?;
        let settings = self.settings.as_ref().map_err(|sentence| halt(sentence))?;
        let left = self.left(call)?;
        let body = json!({
            "chat_id": settings.chat,
            "text": text(&delivery.event, settings.origin.as_deref()),
            "link_preview_options": { "is_disabled": true },
        });
        let Some(refused) = self.send(settings, &body, left).await? else {
            return Ok(Receipt::default());
        };
        let Some(wait) = refused.short_wait(left) else {
            return Err(refused.failed(SERVICE));
        };
        tokio::time::sleep(wait).await;
        let left = left.saturating_sub(wait);
        match self.send(settings, &body, left).await? {
            None => Ok(Receipt::default()),
            Some(refused) => Err(refused.failed(SERVICE)),
        }
    }

    async fn about(&self, _: &Call, _: Nothing) -> Answer<SinkAbout> {
        Ok(SinkAbout {
            id: ID.to_owned(),
            name: "Telegram chat".to_owned(),
        })
    }

    async fn check_settings(&self, _: &Call, _: Nothing) -> Answer<Nothing> {
        self.settings.as_ref().map_err(|sentence| halt(sentence))?;
        Ok(Nothing {})
    }
}
