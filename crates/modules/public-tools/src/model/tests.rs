// SPDX-License-Identifier: Apache-2.0
//! What is sent to the model of the operator, and what counts as an answer.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use ever_pinler_core::env::Env;
use ever_pinler_plugin_api::outbound::{BodyReader, HttpStream, Reason};

use super::*;

/// A model that answers every request with a status and a body, or not at all.
#[derive(Default)]
pub(crate) struct MadeUpModel {
    answer: Mutex<Option<(u16, String)>>,
    asked: Mutex<Vec<HttpRequest>>,
}

impl MadeUpModel {
    pub(crate) fn answers(status: u16, body: impl Into<String>) -> Self {
        let model = Self::default();
        model.answers_now(status, body);
        model
    }

    /// Changes the answer.
    pub(crate) fn answers_now(&self, status: u16, body: impl Into<String>) {
        *self.answer.lock().expect("an answer") = Some((status, body.into()));
    }

    pub(crate) fn says(text: &str) -> Self {
        let message = json!({ "message": { "content": text } });
        Self::answers(200, json!({ "choices": [message] }).to_string())
    }

    /// The requests since the last call.
    pub(crate) fn asked(&self) -> Vec<HttpRequest> {
        std::mem::take(&mut *self.asked.lock().expect("a list"))
    }
}

struct Whole(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Outbound for MadeUpModel {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        self.asked.lock().expect("a list").push(request.clone());
        let answer = self.answer.lock().expect("an answer").clone();
        let Some((status, body)) = answer else {
            return Err(OutboundError::new(Reason::TimedOut, "no answer in 30 s"));
        };
        Ok(HttpStream {
            status,
            url: request.url,
            headers: Vec::new(),
            body: Box::new(Whole(Some(body.into_bytes()))),
        })
    }

    async fn text_records(&self, _name: &str) -> Result<Vec<String>, OutboundError> {
        Err(OutboundError::new(Reason::Other, "nobody asks for them"))
    }
}

fn model(address: &str, name: &str) -> Option<Model> {
    let values = [
        ("PINLER_PUBLIC_TOOLS_MODEL_URL", address),
        ("PINLER_PUBLIC_TOOLS_MODEL", name),
        ("PINLER_PUBLIC_TOOLS_MODEL_KEY", "made-up-key"),
    ];
    let values = values.map(|(name, value)| (name.to_owned(), value.to_owned()));
    let env = Env::from_source(HashMap::from(values));
    Model::of(&env.declared(&settings::variables()).expect("the settings"))
}

#[test]
fn a_model_is_set_up_with_a_safe_address_and_a_name() {
    for address in [
        "https://models.example/v1",
        "https://models.example/v1///",
        "https://10.0.0.5:8443",
        "http://localhost:11434/v1",
        "http://127.0.0.1:11434/v1",
        "http://[::1]:11434/v1",
    ] {
        assert!(model(address, "writer").is_some(), "{address}");
    }
    for address in [
        "",
        "models.example/v1",
        "http://models.example/v1",
        "http://127.0.0.2/v1",
        "ftp://localhost/v1",
        "https://somebody@models.example/v1",
        "https://somebody:made-up@models.example/v1",
    ] {
        assert!(model(address, "writer").is_none(), "{address}");
    }
    let address = "https://models.example/v1";
    assert!(model(address, "").is_none());
    assert!(model(address, &"a".repeat(200)).is_some());
    assert!(model(address, &"a".repeat(201)).is_none());
}

#[tokio::test]
async fn the_request_is_the_one_the_old_server_sent() {
    let server = MadeUpModel::says("Good.");
    let model = model("http://localhost:11434/v1//", "writer").expect("a model");
    let said = model.ask(&server, "Rules.", "Work.").await;
    assert_eq!(said.expect("a text"), "Good.");
    let asked = server.asked();
    let [request] = asked.as_slice() else {
        unreachable!("one request, not {}", asked.len());
    };
    assert_eq!(request.method, Method::Post);
    let address = "http://localhost:11434/v1/chat/completions";
    assert_eq!(request.url.as_str(), address);
    let body: Value = serde_json::from_slice(&request.body.0).expect("a body");
    let expected = json!({
        "model": "writer",
        "temperature": 0.7,
        "max_tokens": 700,
        "messages": [
            { "role": "system", "content": "Rules." },
            { "role": "user", "content": "Work." },
        ],
    });
    assert_eq!(body, expected);
    let key = ("authorization".to_owned(), "Bearer made-up-key".to_owned());
    assert!(request.headers.contains(&key));
    let options = &request.options;
    assert_eq!(
        (options.timeout_ms, options.redirects),
        (30_000, Redirects::Return)
    );
    let hosts = options.allowed_hosts.as_deref().unwrap_or_default();
    let hosts: Vec<_> = hosts
        .iter()
        .map(|host| (host.name.as_str(), host.below))
        .collect();
    assert_eq!(hosts, [("localhost", false)], "no other host gets the key");
}

#[tokio::test]
async fn an_answer_without_a_text_is_no_answer() {
    let model = model("https://models.example", "writer").expect("a model");
    for (server, why) in [
        (MadeUpModel::default(), "no answer in 30 s"),
        (
            MadeUpModel::answers(500, "{}"),
            "The model returned HTTP 500.",
        ),
        (
            MadeUpModel::answers(302, ""),
            "The model returned HTTP 302.",
        ),
        (
            MadeUpModel::answers(200, "<p>"),
            "The model returned no text.",
        ),
        (
            MadeUpModel::answers(200, r#"{"choices":[]}"#),
            "The model returned no text.",
        ),
        (MadeUpModel::says(" \n"), "The model returned no text."),
    ] {
        let said = model.ask(&server, "", "").await;
        let error = said.expect_err(why).to_string();
        assert!(error.contains(why), "{error}");
    }
}

#[tokio::test]
async fn only_the_first_choice_is_read() {
    let model = model("https://models.example", "writer").expect("a model");
    let first = r#"{"choices":[{"message":{"content":"One"}},{"message":{"content":null}},7]}"#;
    let server = MadeUpModel::answers(200, first);
    let said = model.ask(&server, "", "").await;
    assert_eq!(said.expect("a text"), "One");
}
