// SPDX-License-Identifier: Apache-2.0
//! The Telegram channel passes the suite of its contract, and does with every recorded event, answer and setting what
//! the old one did.

use std::collections::HashMap;

use ever_pinler_alert_sink_api::testing::conformance::{self, event};
use ever_pinler_alert_text::testing::{Answer, Chat};
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::Failure;
use ever_pinler_golden_cases::cases;
use ever_pinler_plugin_alert_telegram::{AlertTelegram, BOT_TOKEN, CHAT_ID};
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use serde_json::json;
use time::Duration;
use tokio::time::Instant;

const TOKEN: &str = "4242:made-up-golden-token";
const TAKEN: &str = r#"{"ok":true,"result":{"message_id":1}}"#;

fn telegram() -> Chat<'static> {
    let settings = [(BOT_TOKEN, TOKEN), (CHAT_ID, "-1004242")];
    let settings = settings.map(|(name, value)| (name.to_owned(), value.to_owned()));
    Chat::new(&AlertTelegram, HashMap::from(settings), TAKEN)
}

#[tokio::test]
async fn the_telegram_channel_keeps_the_rules_of_an_alert_channel() {
    conformance::sink(&telegram()).await;
}

#[tokio::test]
async fn every_recorded_alert_reads_as_it_did() {
    let recorded = cases!("alerts/telegram-messages");
    telegram().sends_what_was_recorded(recorded.text).await;
}

#[tokio::test(start_paused = true)]
async fn every_recorded_answer_ends_as_it_did() {
    let recorded = cases!("alerts/telegram-failures");
    let began = Instant::now();
    let passed = || began.elapsed();
    telegram()
        .takes_answers_as_recorded(recorded.text, passed)
        .await;
}

#[tokio::test]
async fn every_recorded_setting_is_taken_or_named() {
    let recorded = cases!("alerts/telegram-start");
    telegram().starts_as_recorded(recorded.text).await;
}

/// The token stands in the address of each request, so the address is told nowhere.
#[tokio::test]
async fn no_error_holds_the_token() {
    let chat = telegram();
    chat.tells_no_secret(&[TOKEN, "made-up-golden-token"]).await;
}

/// A reason of Telegram goes to the log, so a token it repeats is taken out of it.
#[tokio::test]
async fn a_reason_that_repeats_the_token_is_told_without_it() {
    let chat = telegram();
    let description = format!("Bad Request: nothing is at bot{TOKEN}/sendMessage");
    let body = json!({ "ok": false, "description": description });
    chat.service().answers(Answer::of(400, &body.to_string()));
    let refused = chat.deliver(event(1, "run-failed"), Duration::MINUTE).await;
    let refused = refused.expect_err("Telegram refused it");
    let told = "nothing is at bot[redacted]/sendMessage";
    assert!(refused.log.contains(told), "{refused:?}");
    assert!(!format!("{refused:?}").contains(TOKEN));
}

/// The worker waits as long as Telegram asks when the delivery cannot.
#[tokio::test]
async fn a_long_wait_goes_to_the_worker() {
    let chat = telegram();
    let body = json!({ "ok": false, "parameters": { "retry_after": 60 } });
    chat.service().answers(Answer::of(429, &body.to_string()));
    let busy = chat.deliver(event(1, "run-failed"), Duration::MINUTE).await;
    let busy = busy.expect_err("rate limited");
    assert_eq!((busy.kind, busy.wait_seconds), (Failure::Retry, Some(60)));
}

#[test]
fn the_plugin_opens_the_host_of_telegram_alone() {
    assert_eq!(registration_problems(&AlertTelegram), Vec::<String>::new());
    let manifest = AlertTelegram.manifest();
    assert!(!manifest.fake);
    let secret = manifest.env.iter().find(|one| one.name == BOT_TOKEN);
    assert!(secret.is_some_and(|one| one.secret), "{:?}", manifest.env);
    let telegram = HostRule::Named("api.telegram.org".to_owned());
    let opens = manifest
        .capabilities
        .contains(&Capability::Http(vec![telegram]));
    assert!(opens, "{:?}", manifest.capabilities);
    assert_eq!(
        manifest.capabilities.len(),
        2,
        "{:?}",
        manifest.capabilities
    );
}
