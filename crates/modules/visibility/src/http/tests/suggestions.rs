// SPDX-License-Identifier: Apache-2.0
//! Suggestions of new prompts from the writing model, on recorded answers that plant near repeats.

use std::collections::HashSet;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use super::Server;
use crate::domain::suggest::near_key;

async fn server() -> Server {
    let server = super::server_with(include_str!("../../../fixtures/suggestions.json")).await;
    server.drafted_by("fake-writer").await;
    server
}

impl Server {
    async fn suggest(&self, body: Value) -> (StatusCode, Value) {
        self.send(
            &self.owner,
            Method::POST,
            "/prompts/suggestions",
            Some(body),
        )
        .await
    }

    /// What the model was asked last, after the instructions.
    fn last_ask(&self) -> String {
        let asked = self.model.asked();
        let last = asked.last().expect("the model was asked");
        last.messages
            .last()
            .map_or_else(String::new, |message| message.content.clone())
    }
}

fn texts(answer: &Value) -> Vec<String> {
    let suggestions = answer["suggestions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let texts = suggestions
        .iter()
        .map(|one| one["text"].as_str().unwrap_or_default().to_owned());
    texts.collect()
}

#[tokio::test]
async fn a_hundred_suggestions_kept_one_ask_after_another_repeat_nothing() {
    let server = server().await;
    let mut kept: Vec<String> = Vec::new();
    for _ in 0..20 {
        let (status, answer) = server.suggest(json!({ "from": "site" })).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let five = texts(&answer);
        assert_eq!(five.len(), 5, "{answer}");
        for text in five {
            let body = json!({ "text": text, "suggested": true });
            let (status, added) = server
                .send(&server.owner, Method::POST, "/prompts", Some(body))
                .await;
            assert_eq!(
                (status, &added["source"]),
                (StatusCode::CREATED, &json!("suggested")),
                "{added}"
            );
            kept.push(text);
        }
    }
    let mut keys: HashSet<String> = kept.iter().map(|text| near_key(text)).collect();
    assert_eq!(keys.len(), 100, "no two suggestions repeat each other");
    assert!(
        keys.insert(near_key("Best salon booking app")),
        "none repeats the prompt the project had"
    );
    let ask = server.last_ask();
    assert!(
        ask.starts_with("The brand is \"Acme Booking\", the part /salons of the site acme.example.com. Booking for salons.\nStart from what the site offers"),
        "{ask}"
    );
    let newest = format!("Tracked already:\n- {}", kept[94]);
    assert!(
        ask.contains(&newest),
        "the newest prompts are listed first: {ask}"
    );
}

#[tokio::test]
async fn each_source_starts_from_its_own_material() {
    let server = server().await;
    let cases = [
        (json!({ "from": "competitors" }), "\n- Birch Schedule"),
        (
            json!({ "from": "personas" }),
            "\n- Salon owner: Owner; Fewer missed bookings",
        ),
        (
            json!({ "from": "keywords", "lines": "salon deposits\n\nwalk-in booking\nsalon deposits" }),
            "\n- salon deposits\n- walk-in booking\nTracked already:",
        ),
        (
            json!({ "from": "questions", "lines": "deposits\nhow do salons take deposits" }),
            "rewrite the ones that fit as questions a buyer asks an answer engine.\n- how do salons take deposits\nTracked",
        ),
    ];
    for (body, expected) in cases {
        let (status, answer) = server.suggest(body.clone()).await;
        assert_eq!(status, StatusCode::OK, "{body}: {answer}");
        let ask = server.last_ask();
        assert!(ask.contains(expected), "{body}: {ask}");
        assert_eq!(
            (&answer["country"], &answer["language"]),
            (&json!("US"), &json!("en"))
        );
    }
    let instructions = server.model.asked()[0].messages[0].content.clone();
    assert!(instructions.contains("in the language en for buyers in the country US"));

    let refusals = [
        (json!({ "from": "nowhere" }), "invalid_source"),
        (json!({ "from": "keywords" }), "invalid_lines"),
        (
            json!({ "from": "questions", "lines": "deposits" }),
            "no_questions",
        ),
        (json!({ "from": "site", "country": "FR" }), "unknown_market"),
        (
            json!({ "from": "personas", "personaId": "00000000-0000-0000-0000-000000000001" }),
            "unknown_persona",
        ),
    ];
    let asked = server.model.asked().len();
    for (body, code) in refusals {
        let (status, refused) = server.suggest(body.clone()).await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(code)),
            "{body}"
        );
    }
    assert_eq!(
        server.model.asked().len(),
        asked,
        "nothing is asked of a refused source"
    );
    let (_, cost) = server.send(&server.owner, Method::GET, "/cost", None).await;
    let suggestions = cost["byKind"]
        .as_array()
        .and_then(|kinds| kinds.iter().find(|kind| kind["kind"] == "suggest").cloned());
    assert_eq!(
        suggestions.map(|kind| kind["calls"].clone()),
        Some(json!(4)),
        "{cost}"
    );
}

#[tokio::test]
async fn suggestions_wait_for_a_writing_model_that_gave_a_draft() {
    let server = super::server_with(include_str!("../../../fixtures/suggestions.json")).await;
    let refused = async || {
        let (status, refused) = server.suggest(json!({ "from": "site" })).await;
        assert_eq!(
            (status, &refused["code"]),
            (StatusCode::CONFLICT, &json!("no_writing_model"))
        );
    };
    refused().await;
    let body = json!({ "model": "ever.model.fake", "modelName": "fake-writer" });
    let (status, run) = server
        .send(&server.owner, Method::POST, "/setup", Some(body))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    refused().await;
    assert_eq!(server.model.asked().len(), 0, "the model is not asked");
}
