// SPDX-License-Identifier: Apache-2.0
//! The Slack channel passes the suite of its contract, and does with every recorded event, answer and setting what the
//! old one did.

use std::collections::HashMap;
use std::time::Duration;

use ever_pinler_alert_sink_api::testing::conformance::{self, event};
use ever_pinler_alert_text::origin::PUBLIC_URL;
use ever_pinler_alert_text::testing::{Answer, Chat};
use ever_pinler_core::contract::Failure;
use ever_pinler_golden_cases::cases;
use ever_pinler_plugin_alert_slack::{AlertSlack, WEBHOOK_URL};
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use tokio::time::Instant;

const HOOK: &str = "https://hooks.chat.example/services/made-up-golden-hook";

fn slack() -> Chat<'static> {
    let settings = [(WEBHOOK_URL.to_owned(), HOOK.to_owned())];
    Chat::new(&AlertSlack, HashMap::from(settings), "ok")
}

#[tokio::test]
async fn the_slack_channel_keeps_the_rules_of_an_alert_channel() {
    conformance::sink(&slack()).await;
}

#[tokio::test]
async fn every_recorded_alert_reads_as_it_did() {
    let recorded = cases!("alerts/slack-messages");
    slack().sends_what_was_recorded(recorded.text).await;
}

#[tokio::test(start_paused = true)]
async fn every_recorded_answer_ends_as_it_did() {
    let recorded = cases!("alerts/slack-failures");
    let began = Instant::now();
    let passed = || began.elapsed();
    slack()
        .takes_answers_as_recorded(recorded.text, passed)
        .await;
}

#[tokio::test]
async fn every_recorded_setting_is_taken_or_named() {
    let recorded = cases!("alerts/slack-start");
    slack().starts_as_recorded(recorded.text).await;
}

/// Whoever reads the address can post into the channel, so not even its host is told.
#[tokio::test]
async fn no_error_holds_the_address() {
    let chat = slack();
    let secrets = ["hooks.chat.example", "made-up-golden-hook"];
    chat.tells_no_secret(&secrets).await;
}

/// A link that carries one of the signs Slack reads could close itself and open another one.
#[tokio::test]
async fn the_web_address_cannot_write_markup_into_the_message() {
    let origin = [(PUBLIC_URL.to_owned(), "https://a&b.example".to_owned())];
    let chat = slack().with(&HashMap::from(origin));
    let sent = chat.deliver(event(1, "run-failed"), time::Duration::MINUTE);
    sent.await.expect("delivered");
    let bodies = chat.service().bodies().join("\n");
    assert!(
        bodies.contains("https://a&amp;b.example/projects/"),
        "{bodies}"
    );
}

/// A wait that outlasts the caller is left to the next try, and says how long it is.
#[tokio::test(start_paused = true)]
async fn a_wait_longer_than_the_caller_is_not_sat_out() {
    let chat = slack();
    let header = ("retry-after".to_owned(), "3".to_owned());
    let busy = Answer::Status(429, vec![header], "rate_limited".to_owned());
    chat.service().answers(busy);
    let began = Instant::now();
    let caller = time::Duration::seconds(2);
    let refused = chat.deliver(event(1, "run-failed"), caller).await;
    let refused = refused.expect_err("rate limited");
    assert_eq!(refused.kind, Failure::Retry);
    assert_eq!(refused.wait_seconds, Some(3), "the worker waits instead");
    assert_eq!(
        refused.log,
        "Slack rate limited the research alert, retry after 3 seconds."
    );
    assert_eq!(began.elapsed(), Duration::ZERO);
}

#[test]
fn the_plugin_opens_the_host_of_its_webhook_alone() {
    assert_eq!(registration_problems(&AlertSlack), Vec::<String>::new());
    let manifest = AlertSlack.manifest();
    assert!(!manifest.fake);
    let secret = manifest.env.iter().find(|one| one.name == WEBHOOK_URL);
    assert!(secret.is_some_and(|one| one.secret), "{:?}", manifest.env);
    assert_eq!(
        manifest.capabilities.len(),
        2,
        "{:?}",
        manifest.capabilities
    );
}
