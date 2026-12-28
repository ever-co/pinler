// SPDX-License-Identifier: Apache-2.0
//! The summary a writing model the workspace connected proposes for a draft, never saved.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing, Pieces};
use ever_pinler_core::principal::{Principal, Role};
use ever_pinler_model_api::{
    Abilities, ChatReply, ChatRequest, DataPolicy, Description, ModelChat, ModelError, ModelInfo,
    Piece, SchemaSupport,
};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::links::person_of;
use super::{Server, Setup, built, server, the_profile};

const LIST_ID: &str = "github:example-org/awesome-databases";
const WRITER: &str = "test-writer";

/// A writing model that gives the answers it was given, in order, and keeps what it was asked.
#[derive(Debug, Clone, Default)]
pub(super) struct RecordedWriter {
    answers: Arc<Mutex<VecDeque<Answer<ChatReply>>>>,
    asked: Arc<Mutex<Vec<ChatRequest>>>,
}

impl RecordedWriter {
    fn answers(&self, text: &str) {
        let mut reply = ChatReply::text(text);
        reply.model = Some("recorded-model".to_owned());
        reply.input_tokens = Some(210);
        reply.output_tokens = Some(30);
        self.push(Ok(reply));
    }

    fn fails(&self, sentence: &str) {
        let failed = ModelError::Unavailable.error("failed").person(sentence);
        self.push(Err(failed));
    }

    fn push(&self, answer: Answer<ChatReply>) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.push_back(answer);
    }

    fn asked(&self) -> Vec<ChatRequest> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl ModelChat for RecordedWriter {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        let abilities = Abilities {
            schema: SchemaSupport::Native,
            tools: false,
            streaming: false,
            images: false,
        };
        Ok(Description {
            abilities,
            data: DataPolicy::ThisComputer,
            default_model: Some("recorded-model".to_owned()),
        })
    }

    async fn complete(&self, _: &Call, request: ChatRequest) -> Answer<ChatReply> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        let next = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        next.unwrap_or_else(|| Err(ModelError::Unavailable.error("no answer was given")))
    }

    async fn stream(
        &self,
        call: &Call,
        request: ChatRequest,
        _: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        self.complete(call, request).await
    }

    async fn models(&self, _: &Call, _: Nothing) -> Answer<Vec<ModelInfo>> {
        Ok(Vec::new())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

/// A project with a profile, an entry prepared for the made-up list, and the path that asks for its summary.
struct Drafted {
    caller: Principal,
    entries: String,
    entry: Value,
}

impl Drafted {
    async fn on(server: &Server) -> Self {
        let [acme, _] = two_workspaces();
        let caller = operator_of(&acme);
        let project = server.project(&acme);
        let profile = format!("/v1/projects/{}/profile", project.uuid());
        server
            .send(&caller, Method::PUT, &profile, Some(the_profile()))
            .await;
        let entries = format!("/v1/projects/{}/submissions", project.uuid());
        let asked = json!({ "destinationId": LIST_ID, "section": "Relational" });
        let (status, entry) = server
            .send(&caller, Method::POST, &entries, Some(asked))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{entry}");
        Self {
            caller,
            entries,
            entry,
        }
    }

    fn suggestion(&self, entry: &Value) -> String {
        let id = entry["id"].as_str().unwrap_or_default();
        format!("{}/{id}/summary-suggestion", self.entries)
    }

    async fn ask(&self, server: &Server, entry: &Value, writer: &str) -> (StatusCode, Value) {
        let path = self.suggestion(entry);
        let body = json!({ "writerId": writer });
        server
            .send(&self.caller, Method::POST, &path, Some(body))
            .await
    }
}

fn message(answer: &(StatusCode, Value)) -> (StatusCode, Option<&str>) {
    (answer.0, answer.1["message"].as_str())
}

async fn with_writer() -> (Server, RecordedWriter) {
    let writer = RecordedWriter::default();
    let model: Arc<dyn ModelChat> = Arc::new(writer.clone());
    let setup = Setup {
        model: Some(model),
        ..Setup::default()
    };
    (built(setup).await, writer)
}

#[tokio::test]
async fn the_connected_model_writes_a_summary_within_the_limit_without_saving_it() {
    let (server, writer) = with_writer().await;
    let drafted = Drafted::on(&server).await;
    let entry = &drafted.entry;
    let (status, _) = drafted.ask(&server, entry, "Not A Writer").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let [_, birch] = two_workspaces();
    let path = drafted.suggestion(entry);
    let body = Some(json!({ "writerId": WRITER }));
    let stranger = server
        .send(&operator_of(&birch), Method::POST, &path, body.clone())
        .await;
    assert_eq!(
        message(&stranger),
        (StatusCode::NOT_FOUND, Some("Project was not found."))
    );
    let viewer = person_of(&two_workspaces()[0], Role::Viewer);
    let request = Request::builder().method(Method::POST).uri(&path);
    let (status, _) = server.send_built(&viewer, request, body, true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a viewer asks no model");
    assert!(writer.asked().is_empty(), "nobody asked the model yet");

    writer.answers(r#"{"summary":"Queries PostgreSQL from any MCP client."}"#);
    let (status, written) = drafted.ask(&server, entry, WRITER).await;
    assert_eq!(status, StatusCode::OK, "{written}");
    let line =
        "[Pg Bridge](https://pg-bridge.example.com) - Queries PostgreSQL from any MCP client.";
    let expected = json!({
        "writerId": WRITER, "summary": "Queries PostgreSQL from any MCP client.", "entry": line,
        "maxLength": 120, "model": "recorded-model", "inputTokens": 210, "outputTokens": 30,
    });
    assert_eq!(written, expected);
    let asked = writer.asked();
    let sent = &asked[0];
    assert_eq!(sent.max_tokens, 1024);
    assert_eq!(
        sent.schema.as_ref().map(|schema| &schema["required"]),
        Some(&json!(["summary"]))
    );
    let system = &sent.messages[0].content;
    assert!(
        system.contains("Awesome Databases, a curated list about"),
        "{system}"
    );
    assert!(system.contains("at most 120 characters"), "{system}");
    assert!(
        system.contains("The destination asks: One product per pull request."),
        "{system}"
    );
    let product = &sent.messages[1].content;
    assert!(product.contains(
        "Summary: Query PostgreSQL databases from any MCP client.\nDescription: A server"
    ));

    let read = format!(
        "{}/{}",
        drafted.entries,
        entry["id"].as_str().unwrap_or_default()
    );
    let (_, untouched) = server.send(&drafted.caller, Method::GET, &read, None).await;
    assert_eq!(untouched["id"], entry["id"]);
    assert_eq!(untouched["entryOverride"], Value::Null, "nothing is saved");
    assert_eq!(untouched["contentHash"], entry["contentHash"]);
    let kept = json!({ "entry": line });
    let (status, changed) = server
        .send(&drafted.caller, Method::PATCH, &read, Some(kept))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["change"]["entry"], format!("- {line}"));
    assert_eq!(changed["problems"], json!([]));
}

#[tokio::test]
async fn a_summary_the_model_cannot_give_or_an_entry_that_takes_none_says_so() {
    let (server, writer) = with_writer().await;
    let drafted = Drafted::on(&server).await;
    let entry = &drafted.entry;
    writer.answers(&format!(r#"{{"summary":"{}"}}"#, "x".repeat(121)));
    let long = drafted.ask(&server, entry, WRITER).await;
    let sentence = "The model wrote 121 characters and this destination takes up to 120. Ask again or write it yourself.";
    assert_eq!(message(&long), (StatusCode::BAD_GATEWAY, Some(sentence)));
    writer.answers("Here is a summary.");
    let prose = drafted.ask(&server, entry, WRITER).await;
    let sentence = "The model answered with something other than a summary. Try again.";
    assert_eq!(message(&prose), (StatusCode::BAD_GATEWAY, Some(sentence)));
    writer.fails("Test writer is over its rate limit.");
    let limited = drafted.ask(&server, entry, WRITER).await;
    let sentence = "Test writer is over its rate limit.";
    assert_eq!(message(&limited), (StatusCode::BAD_GATEWAY, Some(sentence)));

    let asked = writer.asked().len();
    let closed = json!({ "destinationId": "directory:closed-example" });
    let (status, closed) = server
        .send(
            &drafted.caller,
            Method::POST,
            &drafted.entries,
            Some(closed),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{closed}");
    let refused = drafted.ask(&server, &closed, WRITER).await;
    let sentence = "Closed Example refuses generated text. Write its summary in your own words.";
    assert_eq!(message(&refused), (StatusCode::CONFLICT, Some(sentence)));
    let id = entry["id"].as_str().unwrap_or_default();
    let withdraw = format!("{}/{id}/withdraw", drafted.entries);
    let (status, _) = server
        .send(&drafted.caller, Method::POST, &withdraw, Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::OK);
    let sent = drafted.ask(&server, entry, WRITER).await;
    let sentence = "Only a submission that has not been sent can get a new summary.";
    assert_eq!(message(&sent), (StatusCode::CONFLICT, Some(sentence)));
    assert_eq!(writer.asked().len(), asked, "a refused entry asks no model");
}

#[tokio::test]
async fn a_writing_model_the_installation_lacks_is_not_found() {
    let server = server().await;
    let drafted = Drafted::on(&server).await;
    let missing = drafted.ask(&server, &drafted.entry, WRITER).await;
    let sentence = "Writing model was not found.";
    assert_eq!(message(&missing), (StatusCode::NOT_FOUND, Some(sentence)));
}
