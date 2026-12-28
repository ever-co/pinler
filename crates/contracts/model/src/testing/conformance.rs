// SPDX-License-Identifier: Apache-2.0
//! What every model provider holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_model() {
//!     conformance::model(&ClaudeBench::new()).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, CallError, Nothing};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::json;

use crate::{
    ChatReply, ChatRequest, Description, Image, Message, ModelChat, ModelError, ModelInfo, Piece,
    Stop, Tool, ToolCall,
};

/// The wait, in seconds, a service names when an account is over its limit.
pub const LIMIT_WAIT: u64 = 30;

/// How the service behind a provider meets the next call.
#[derive(Debug, Clone, PartialEq)]
pub enum Situation {
    /// It answers, and the provider hands back this.
    Answers(ChatReply),
    /// It calls this tool and waits for its result.
    CallsTool(ToolCall),
    /// It offers these models.
    Offers(Vec<ModelInfo>),
    /// It fails in the way the provider reports as this. Over a limit, it names a wait of [`LIMIT_WAIT`] seconds.
    Fails(ModelError),
}

/// What the suite needs of the provider it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The provider under test, with made-up settings, its service played by the bench.
    fn model(&self) -> Arc<dyn ModelChat>;

    /// What the provider has to say about itself with those settings.
    fn expected(&self) -> Description;

    /// Whether its manifest says that it answers `configured` itself.
    fn answers_configured(&self) -> bool;

    /// Makes the service meet the next call this way. False when the service of this provider never does, such as a
    /// model on this computer that has no key to refuse.
    async fn next(&self, situation: Situation) -> bool;
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn question() -> ChatRequest {
    let messages = vec![
        Message::system("Answer in one sentence."),
        Message::user("When is the salon open on Sundays?"),
    ];
    ChatRequest::new(messages, 100)
}

/// A finished answer as a service reports it in full.
#[must_use]
pub fn sample_reply() -> ChatReply {
    ChatReply {
        model: Some("made-up-model".to_owned()),
        input_tokens: Some(210),
        output_tokens: Some(30),
        ..ChatReply::text("Open on Sundays from 10 to 4.")
    }
}

fn sample_tool() -> Tool {
    Tool {
        name: "opening_hours".to_owned(),
        description: "The opening hours of a place.".to_owned(),
        input: json!({ "type": "object", "properties": { "place": { "type": "string" } }, "required": ["place"] }),
    }
}

fn sample_image() -> Image {
    Image {
        media_type: "image/png".to_owned(),
        data: "iVBORw0KGgo=".to_owned(),
    }
}

/// Runs the whole suite against one provider, in both forms.
pub async fn model(bench: &dyn Bench) {
    for (form, model) in both_forms::<dyn ModelChat>(bench.model()) {
        it_describes_itself(bench, &*model, form).await;
        it_answers(bench, &*model, form).await;
        it_streams_the_same_answer(bench, &*model, form).await;
        it_follows_its_schema_flag(bench, &*model, form).await;
        it_refuses_what_it_cannot_do(bench, &*model, form).await;
        it_calls_tools_when_it_can(bench, &*model, form).await;
        it_lists_its_models(bench, &*model, form).await;
        it_names_each_failure(bench, &*model, form).await;
        it_leaves_configured_to_the_host_unless_it_says_otherwise(bench, &*model, form).await;
    }
}

async fn it_describes_itself(bench: &dyn Bench, model: &dyn ModelChat, form: Form) {
    let first = model
        .describe(&call(), Nothing {})
        .await
        .expect("a description");
    assert_eq!(first, bench.expected(), "{form:?}");
    let again = model
        .describe(&call(), Nothing {})
        .await
        .expect("a description");
    assert_eq!(again, first, "{form:?}: the same while the settings stay");
}

async fn it_answers(bench: &dyn Bench, model: &dyn ModelChat, form: Form) {
    assert!(
        bench.next(Situation::Answers(sample_reply())).await,
        "every service answers"
    );
    let reply = model.complete(&call(), question()).await;
    assert_eq!(reply.expect("an answer"), sample_reply(), "{form:?}");
}

async fn it_streams_the_same_answer(bench: &dyn Bench, model: &dyn ModelChat, form: Form) {
    assert!(
        bench.next(Situation::Answers(sample_reply())).await,
        "every service answers"
    );
    let mut pieces: Vec<Piece> = Vec::new();
    let reply = model.stream(&call(), question(), &mut pieces).await;
    let reply = reply.expect("an answer");
    assert_eq!(
        reply,
        sample_reply(),
        "{form:?}: the final answer of a stream is the answer"
    );
    let joined: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
    if bench.expected().abilities.streaming {
        assert!(
            !pieces.is_empty(),
            "{form:?}: a provider that streams sends pieces"
        );
        assert_eq!(joined, reply.text, "{form:?}: the pieces make up the text");
    } else {
        assert_eq!(
            pieces,
            [],
            "{form:?}: a provider that cannot stream sends no piece"
        );
    }
}

/// Every provider takes a request with a schema. One that cannot hold the answer to it leaves the check to the
/// caller, as the rewrite helper reads its ideas from plain text.
async fn it_follows_its_schema_flag(bench: &dyn Bench, model: &dyn ModelChat, form: Form) {
    assert!(
        bench.next(Situation::Answers(sample_reply())).await,
        "every service answers"
    );
    let schema = json!({
        "type": "object",
        "properties": { "answer": { "type": "string" } },
        "required": ["answer"],
        "additionalProperties": false,
    });
    let reply = model.complete(&call(), question().schema(schema)).await;
    let schema_flag = bench.expected().abilities.schema;
    assert_eq!(
        reply.expect("an answer").text,
        sample_reply().text,
        "{form:?} {schema_flag:?}"
    );
}

fn assert_refused(answer: Result<ChatReply, CallError>, what: &str, form: Form) {
    let refused = answer.expect_err(what);
    assert_eq!(
        ModelError::of(&refused),
        Some(ModelError::Refused),
        "{form:?}: {what}: {refused:?}"
    );
}

async fn it_refuses_what_it_cannot_do(bench: &dyn Bench, model: &dyn ModelChat, form: Form) {
    let abilities = bench.expected().abilities;
    if !abilities.tools {
        let with_tools = question().tools(vec![sample_tool()]);
        assert_refused(
            model.complete(&call(), with_tools.clone()).await,
            "tools",
            form,
        );
        assert_refused(
            model.stream(&call(), with_tools, &mut Vec::new()).await,
            "tools",
            form,
        );
    }
    if !abilities.images {
        let mut with_image = question();
        let last = with_image.messages.pop().expect("a question");
        with_image.messages.push(last.image(sample_image()));
        assert!(with_image.has_images());
        assert_refused(
            model.complete(&call(), with_image.clone()).await,
            "a picture",
            form,
        );
        assert_refused(
            model.stream(&call(), with_image, &mut Vec::new()).await,
            "a picture",
            form,
        );
    }
}

async fn it_calls_tools_when_it_can(bench: &dyn Bench, model: &dyn ModelChat, form: Form) {
    if !bench.expected().abilities.tools {
        return;
    }
    let called = ToolCall {
        id: "call-1".to_owned(),
        name: "opening_hours".to_owned(),
        input: json!({ "place": "the salon" }),
    };
    assert!(
        bench.next(Situation::CallsTool(called.clone())).await,
        "a service with tools calls them"
    );
    let request = question().tools(vec![sample_tool()]);
    let reply = model
        .complete(&call(), request)
        .await
        .expect("a call of a tool");
    assert_eq!(reply.tool_calls, [called], "{form:?}");
    assert_eq!(reply.stop, Stop::ToolCalls, "{form:?}");
}

async fn it_lists_its_models(bench: &dyn Bench, model: &dyn ModelChat, form: Form) {
    let offered = vec![
        ModelInfo {
            id: "made-up-model".to_owned(),
            name: Some("Made-up model".to_owned()),
            context_tokens: Some(200_000),
        },
        ModelInfo {
            id: "made-up-small".to_owned(),
            name: None,
            context_tokens: None,
        },
    ];
    if !bench.next(Situation::Offers(offered.clone())).await {
        return;
    }
    let listed = model.models(&call(), Nothing {}).await.expect("the models");
    assert_eq!(listed, offered, "{form:?}");
}

async fn it_names_each_failure(bench: &dyn Bench, model: &dyn ModelChat, form: Form) {
    for kind in ModelError::ALL {
        for streamed in [false, true] {
            if !bench.next(Situation::Fails(kind)).await {
                continue;
            }
            let answer = if streamed {
                model.stream(&call(), question(), &mut Vec::new()).await
            } else {
                model.complete(&call(), question()).await
            };
            let failed = answer.expect_err("a failure");
            let named = ModelError::of(&failed);
            assert_eq!(
                named,
                Some(kind),
                "{form:?}, streamed {streamed}: {failed:?}"
            );
            if kind == ModelError::LimitReached {
                assert_eq!(
                    failed.wait_seconds,
                    Some(LIMIT_WAIT),
                    "{form:?}: the wait the service named"
                );
            }
            let sentence = failed.person.as_deref().unwrap_or("a sentence");
            assert!(
                !sentence.trim().is_empty(),
                "{form:?}: a sentence for a person is never empty"
            );
        }
    }
}

async fn it_leaves_configured_to_the_host_unless_it_says_otherwise(
    bench: &dyn Bench,
    model: &dyn ModelChat,
    form: Form,
) {
    let answer = model.configured(&call(), Nothing {}).await;
    let configured = answer.expect("an answer without calling anybody");
    if !bench.answers_configured() {
        assert!(
            configured,
            "{form:?}: the host decides from the credentials alone"
        );
    }
}
