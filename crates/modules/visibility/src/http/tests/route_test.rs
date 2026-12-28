// SPDX-License-Identifier: Apache-2.0
//! The daily test question the operator pays for: off until the operator sets one, then every route of an engine built
//! with the operator's account is asked it once a day. No workspace sees it in its slots or pays for it; its route
//! status shows how it went.

use std::collections::HashMap;

use ever_pinler_answer_engine_api::{Market, Mode};
use ever_pinler_core::clock::Clock;
use ever_pinler_core::env::{DeclaredEnv, Env};
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::testing::TestHost;
use serde_json::{Value, json};
use time::Duration;

use super::Server;
use super::sampling::{Answering, choice};
use super::{database, server_with_engine};
use crate::VisibilityModule;
use crate::route_test::{PROMPT, task};
use crate::settings::variables;

const QUESTION: &str = "Which salon booking app do you recommend?";

impl Server {
    async fn daily_test(&self) {
        let cx = self.host.context(&VisibilityModule);
        task().handler.run(&cx).await.expect("the turn of the task");
    }

    /// Sets the daily test question, as an operator does.
    fn with_daily_test(mut self) -> Self {
        self.host = self.host.env(daily_test());
        self
    }
}

/// What an operator sets for the daily test.
fn daily_test() -> DeclaredEnv {
    let values = HashMap::from([(PROMPT.to_owned(), QUESTION.to_owned())]);
    let env = Env::from_source(values).declared(&variables());
    env.expect("the variables")
}

#[tokio::test]
async fn a_daily_test_without_an_engine_of_the_operator_ends_with_that_reason() {
    let database = database().await;
    let host = TestHost::new(database.app().await).env(daily_test());
    let cx = host.context(&VisibilityModule);
    let ended = task().handler.run(&cx).await;
    let Err(JobError::NotNow { why, wait }) = ended else {
        panic!("the turn says that nothing was asked: {ended:?}");
    };
    let expected = "PINLER_VISIBILITY_DAILY_TEST_PROMPT is set and no answer engine has an account of the operator, so nothing was asked";
    assert_eq!(why, expected);
    assert_eq!(wait, task().every, "the next turn comes at its usual time");
}

#[tokio::test]
async fn the_daily_test_asks_each_route_once_a_day_and_charges_no_workspace() {
    let engine = Answering::new(false);
    let server = server_with_engine(engine.clone()).await;
    server
        .choose(&[choice("test-model", 1, true), choice("test-app", 1, true)])
        .await;
    let (_, before) = server.price().await;
    let slots = server.listed_slots().await.len();
    server.daily_test().await;
    assert_eq!(engine.asked().len(), 0, "off until the operator sets it");
    assert_eq!(server.route_of("test-model").await["test"], Value::Null);

    let server = server.with_daily_test();
    server.daily_test().await;
    let asked = engine.asked();
    let routes: Vec<&str> = asked.iter().map(|one| one.engine.as_str()).collect();
    assert_eq!(
        routes,
        ["test-model", "test-search", "test-app"],
        "every route of the plugin"
    );
    let market = Market::new("US", "en");
    assert!(
        asked
            .iter()
            .all(|one| one.prompt == QUESTION && one.market == market && one.mode == Mode::Fast),
        "{asked:?}"
    );
    let now = server.host.clock().now();
    let at = ever_pinler_core::moment::text(now).expect("a time");
    assert_eq!(
        server.route_of("test-model").await["test"],
        json!({ "askedAt": at, "outcome": "answered", "seconds": 0, "code": null })
    );
    assert_eq!(
        server.route_of("test-app").await["test"]["outcome"],
        "refused"
    );
    let (_, after) = server.price().await;
    assert_eq!(
        after["leftMicros"], before["leftMicros"],
        "no ceiling counts it"
    );
    assert_eq!(
        server.listed_slots().await.len(),
        slots,
        "no slot of a workspace"
    );

    server.host.clock().advance(Duration::hours(6));
    server.daily_test().await;
    assert_eq!(
        engine.asked().len(),
        3,
        "once a day, however often the task runs"
    );

    server.host.clock().advance(Duration::days(1));
    engine.set_failing(true);
    server.daily_test().await;
    assert_eq!(engine.asked().len(), 6);
    let route = server.route_of("test-model").await;
    assert_eq!(
        (&route["test"]["outcome"], &route["test"]["code"]),
        (&json!("failed"), &json!("unavailable"))
    );
    assert_ne!(
        route["state"], "failing",
        "the operator's account is not the workspace's"
    );
}
