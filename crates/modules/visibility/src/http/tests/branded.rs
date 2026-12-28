// SPDX-License-Identifier: Apache-2.0
//! Branded and unbranded prompts: worked out from the brand's names, set by hand, worked out again when the names
//! change, listed apart and counted.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use super::{Server, the_brand};

impl Server {
    async fn listed(&self, query: &str) -> Value {
        let path = format!("/prompts{query}");
        let (status, listed) = self.send(&self.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed
    }

    async fn id_of(&self, text: &str) -> String {
        let listed = self.listed("").await;
        let prompts = listed["prompts"].as_array().expect("prompts");
        let found = prompts.iter().find(|one| one["text"] == text);
        found
            .and_then(|one| one["id"].as_str())
            .expect("the prompt")
            .to_owned()
    }

    async fn set_branded(&self, text: &str, branded: Value) -> Value {
        let path = format!("/prompts/{}", self.id_of(text).await);
        let body = json!({ "branded": branded });
        let (status, changed) = self
            .send(&self.owner, Method::PATCH, &path, Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "{changed}");
        changed
    }

    async fn branded_texts(&self) -> Vec<String> {
        let listed = self.listed("?branded=true").await;
        let prompts = listed["prompts"].as_array().expect("prompts");
        let texts = prompts.iter().filter_map(|one| one["text"].as_str());
        texts.map(str::to_owned).collect()
    }
}

const PASTED: [&str; 5] = [
    "Is Acme Booking good for a small salon?",
    "Acme or another app for nail salons?",
    "Which salon app sends reminders by text?",
    "Is Glossbook cheaper than the others?",
    "Glossbook reviews from salon owners",
];

#[tokio::test]
async fn an_other_name_flips_the_prompts_that_hold_it_except_those_set_by_hand() {
    let server = super::server().await;
    let owner = &server.owner;
    let (status, _) = server
        .send(owner, Method::PUT, "/brand", Some(the_brand()))
        .await;
    assert_eq!(status, StatusCode::OK);
    let body = json!({ "lines": PASTED.join("\n") });
    let (status, report) = server
        .send(owner, Method::POST, "/prompts/paste", Some(body))
        .await;
    assert_eq!(
        (status, &report["saved"]),
        (StatusCode::OK, &json!(5)),
        "{report}"
    );
    let first = [
        "Is Acme Booking good for a small salon?",
        "Acme or another app for nail salons?",
    ];
    assert_eq!(
        server.branded_texts().await,
        first,
        "worked out from the brand's names"
    );

    let by_hand = server
        .set_branded("Glossbook reviews from salon owners", json!(false))
        .await;
    assert_eq!(
        (&by_hand["branded"], &by_hand["brandedSetBy"]),
        (&json!(false), &json!("person"))
    );
    server
        .set_branded("Which salon app sends reminders by text?", json!(true))
        .await;

    let mut renamed = the_brand();
    renamed["otherNames"] = json!(["Acme", "Glossbook"]);
    let (status, _) = server
        .send(owner, Method::PUT, "/brand", Some(renamed))
        .await;
    assert_eq!(status, StatusCode::OK);
    let flipped = [
        "Is Acme Booking good for a small salon?",
        "Acme or another app for nail salons?",
        "Which salon app sends reminders by text?",
        "Is Glossbook cheaper than the others?",
    ];
    assert_eq!(
        server.branded_texts().await,
        flipped,
        "the hand-set ones stay as they were set"
    );

    let again = server
        .set_branded("Glossbook reviews from salon owners", Value::Null)
        .await;
    assert_eq!(
        (&again["branded"], &again["brandedSetBy"]),
        (&json!(true), &json!("worked_out"))
    );
    let unbranded = server.listed("?branded=false").await;
    assert_eq!(
        unbranded["prompts"].as_array().map(Vec::len),
        Some(1),
        "{unbranded}"
    );
    assert_eq!(
        unbranded["split"],
        json!({ "branded": 5, "unbranded": 1 }),
        "the seeded prompt has no name"
    );
}

#[tokio::test]
async fn a_new_text_is_worked_out_again_unless_set_by_hand() {
    let server = super::server().await;
    let owner = &server.owner;
    server
        .send(owner, Method::PUT, "/brand", Some(the_brand()))
        .await;
    let body = json!({ "text": "Which booking app suits a salon?" });
    let (status, added) = server
        .send(owner, Method::POST, "/prompts", Some(body))
        .await;
    assert_eq!(
        (status, &added["branded"]),
        (StatusCode::CREATED, &json!(false)),
        "{added}"
    );
    let path = format!("/prompts/{}", added["id"].as_str().expect("an id"));
    let renamed = json!({ "text": "Does Acme Booking suit a salon?" });
    let (_, changed) = server
        .send(owner, Method::PATCH, &path, Some(renamed))
        .await;
    assert_eq!(
        changed["branded"], true,
        "a worked-out prompt follows its text"
    );
    server
        .send(
            owner,
            Method::PATCH,
            &path,
            Some(json!({ "branded": false })),
        )
        .await;
    let back = json!({ "text": "Does Acme Booking suit a small salon?" });
    let (_, kept) = server.send(owner, Method::PATCH, &path, Some(back)).await;
    assert_eq!(
        (&kept["branded"], &kept["brandedSetBy"]),
        (&json!(false), &json!("person"))
    );
}
