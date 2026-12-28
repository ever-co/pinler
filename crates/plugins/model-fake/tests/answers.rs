// SPDX-License-Identifier: Apache-2.0
//! The fake answers what the old fixture writer answered, holds answers at gates and keeps what was asked.

use std::sync::Arc;

use ever_pinler_core::contract::{Call, Contract};
use ever_pinler_model_api::{ChatReply, ChatRequest, Message, ModelChat, ModelError, Piece};
use ever_pinler_plugin_model_fake::{FakeModel, ModelFake, Scripted};
use ever_pinler_test_utils::{call_in, two_workspaces};

const OLD_ANSWERS: &str = include_str!("../answers/old-api-tests.json");

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn write() -> ChatRequest {
    let messages = vec![
        Message::system("Write an article."),
        Message::user("Salon no-shows."),
    ];
    ChatRequest::new(messages, 1024)
}

/// What the old fixture handed back: text, model and the two counts, as the old tests set them.
type OldReply = (&'static str, Option<&'static str>, Option<u64>, Option<u64>);

const OLD_REPLIES: [OldReply; 6] = [
    (
        "Here is your article about salons.",
        Some("test-model"),
        Some(900),
        Some(1400),
    ),
    (
        r#"{"summary":"Tracks research evidence for small teams."}"#,
        Some("test-model"),
        Some(210),
        Some(30),
    ),
    ("Here is a summary.", None, None, None),
    ("Not a pitch", Some("test-model"), None, None),
    (
        r#"{"subject":"A tenth app","body":"Hi Dana, Slotwise books salon chairs."}"#,
        Some("test-model"),
        Some(700),
        Some(120),
    ),
    (
        r#"{"subject":"Checking in","body":"Hi Dana, did my note about Slotwise reach you?"}"#,
        Some("test-model"),
        None,
        None,
    ),
];

#[tokio::test]
async fn the_answers_of_the_old_api_tests_come_out_equal() {
    let fake = FakeModel::from_file(OLD_ANSWERS).expect("the file");
    for (text, model, input, output) in OLD_REPLIES {
        let reply = fake.complete(&call(), write()).await.expect("a reply");
        let came = (
            reply.text.as_str(),
            reply.model.as_deref(),
            reply.input_tokens,
            reply.output_tokens,
        );
        assert_eq!(came, (text, model, input, output));
    }
    let held = fake.clone();
    let waiting = tokio::spawn(async move { held.complete(&call(), write()).await });
    while !fake.holds("held") {
        tokio::task::yield_now().await;
    }
    fake.open("held");
    let released = waiting.await.expect("the call").expect("a reply");
    assert_eq!(released.text, "{}");
    for _ in 0..2 {
        let over = fake
            .complete(&call(), write())
            .await
            .expect_err("over its limit");
        assert_eq!(ModelError::of(&over), Some(ModelError::LimitReached));
        assert_eq!(
            over.person.as_deref(),
            Some("Test writer is over its rate limit.")
        );
        assert_eq!(over.wait_seconds, Some(60));
    }
    assert_eq!(
        fake.asked().len(),
        9,
        "the last answer stays for every call after it"
    );
}

#[tokio::test]
async fn a_stream_sends_its_pieces_before_the_gate_and_the_answer_after_it() {
    let fake = FakeModel::default();
    let answer = Scripted::reply(ChatReply::text("Open on Sundays."))
        .in_pieces(&["Open ", "on Sundays."])
        .held_at("slow");
    fake.answer(answer).expect("a sound answer");
    let streaming = fake.clone();
    let waiting = tokio::spawn(async move {
        let mut pieces: Vec<Piece> = Vec::new();
        let reply = streaming.stream(&call(), write(), &mut pieces).await;
        (pieces, reply)
    });
    while !fake.holds("slow") {
        tokio::task::yield_now().await;
    }
    assert!(!waiting.is_finished());
    fake.open("slow");
    let (pieces, reply) = waiting.await.expect("the call");
    let texts: Vec<&str> = pieces.iter().map(|piece| piece.text.as_str()).collect();
    assert_eq!(texts, ["Open ", "on Sundays."]);
    assert_eq!(reply.expect("a reply").text, "Open on Sundays.");
}

#[tokio::test]
async fn a_model_with_no_answer_set_is_unavailable() {
    let fake = FakeModel::default();
    let failed = fake
        .complete(&call(), write())
        .await
        .expect_err("nothing set");
    assert_eq!(ModelError::of(&failed), Some(ModelError::Unavailable));
}

#[test]
fn a_file_with_an_answer_set_wrong_is_refused() {
    let both = r#"{ "answers": [{ "reply": { "text": "a" }, "error": { "code": "refused" } }] }"#;
    let refused = FakeModel::from_file(both).expect_err("both");
    assert_eq!(refused, "an answer has a reply or an error, and only one");
    let unknown = r#"{ "answers": [{ "error": { "code": "on_fire" } }] }"#;
    assert_eq!(
        FakeModel::from_file(unknown).expect_err("unknown"),
        "on_fire is no error of a model"
    );
    let member = r#"{ "answers": [{ "reply": { "text": "a" }, "delay": 5 }] }"#;
    assert!(FakeModel::from_file(member).is_err(), "an unknown member");
    let fake = FakeModel::default();
    let neither = Scripted {
        reply: None,
        error: None,
        pieces: None,
        gate: None,
    };
    assert!(fake.answer(neither).is_err());
}

#[tokio::test]
async fn each_connection_keeps_its_key_as_the_old_fixture_did() {
    let plugin = ModelFake::default();
    plugin
        .0
        .answer(Scripted::reply(ChatReply::text("Hi")))
        .expect("a sound answer");
    let mut registrar = ever_pinler_plugin_api::plugin::Registrar::default();
    ever_pinler_plugin_api::plugin::Plugin::register(&plugin, &mut registrar);
    let registrations = registrar.into_registrations();
    let [registration] = registrations.as_slice() else {
        panic!("one registration: {registrations:?}");
    };
    assert_eq!(registration.contract, <dyn ModelChat as Contract>::CONTRACT);
    let clock = Arc::new(ever_pinler_test_utils::test_clock());
    let host = ever_pinler_plugin_api::host::HostHandle::builder(
        ever_pinler_core::name::PluginId::from_static("ever.model.fake"),
        clock,
    )
    .credentials([("apiKey", "workspace-key")])
    .build();
    let built = (registration.factory)(host).expect("built");
    let model = built.get::<dyn ModelChat>().expect("a model");
    model.complete(&call(), write()).await.expect("a reply");
    let asked = plugin.0.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].key.as_deref(), Some("workspace-key"));
    assert_eq!(asked[0].request.max_tokens, 1024);
}
