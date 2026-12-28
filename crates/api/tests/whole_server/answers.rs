// SPDX-License-Identifier: Apache-2.0
//! The daily test question of the operator, on a real host: it goes to the engines the operator has an account for, and
//! where there is none its turn says so.

use ever_pinler_api::compose;
use ever_pinler_plugin_answer_fake::AnswerFake;

use crate::server::Server;

const PROMPT: (&str, &str) = (
    "PINLER_VISIBILITY_DAILY_TEST_PROMPT",
    "Which salon booking app do you recommend?",
);

#[tokio::test]
async fn the_daily_test_question_reaches_every_route_of_an_engine_the_operator_connected() {
    let made_up = AnswerFake::built_in().expect("made-up engines");
    let server = Server::start(&compose().plugin(made_up.clone()), &[PROMPT]).await;
    let said = server.task("visibility", "daily-test").await;
    assert_eq!(said, None, "nothing is wrong");
    let asked = made_up.0.asked();
    let asked: Vec<(&str, &str)> = asked
        .iter()
        .map(|one| (one.engine.as_str(), one.prompt.as_str()))
        .collect();
    let expected = ["fake-model", "fake-search", "fake-app"].map(|route| (route, PROMPT.1));
    assert_eq!(asked, expected);
}

#[tokio::test]
async fn the_daily_test_question_without_a_connected_engine_says_that_nothing_was_asked() {
    let server = Server::start(&compose(), &[PROMPT]).await;
    let said = server.task("visibility", "daily-test").await;
    let expected = "PINLER_VISIBILITY_DAILY_TEST_PROMPT is set and no answer engine has an account of the operator, so nothing was asked";
    assert_eq!(said.as_deref(), Some(expected));
}
