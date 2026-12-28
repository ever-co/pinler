// SPDX-License-Identifier: Apache-2.0
//! Variants of a prompt, the language found on save, and translations drafted by the writing model.

use axum::http::{Method, StatusCode};
use ever_pinler_answer_engine_api::{Market, Mode};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use super::Server;
use crate::domain::asking::question;
use crate::store::prompts::prompts_of;
use crate::tables::setup::prompt;

const ENGLISH: &str = "Which salon booking app sends reminders by text?";
const GERMAN: &str = "Welche Buchungs-App für Salons erinnert per SMS an Termine?";

async fn server() -> Server {
    let server = super::server_with(include_str!("../../../fixtures/translations.json")).await;
    let markets = json!({ "markets": [
        { "country": "US", "language": "en", "isDefault": true },
        { "country": "DE", "language": "de", "isDefault": false },
    ] });
    let (status, saved) = server
        .send(&server.owner, Method::PUT, "/markets", Some(markets))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    server
}

impl Server {
    async fn add(&self, text: &str) -> Value {
        let body = json!({ "text": text });
        let (status, added) = self
            .send(&self.owner, Method::POST, "/prompts", Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{added}");
        added
    }

    async fn variant(&self, of: &Value, body: Value) -> (StatusCode, Value) {
        let path = format!("/prompts/{}/variants", id(of));
        self.send(&self.owner, Method::POST, &path, Some(body))
            .await
    }

    async fn translate(&self, of: &Value, languages: &[&str]) -> (StatusCode, Value) {
        let path = format!("/prompts/{}/translations", id(of));
        let body = json!({ "languages": languages });
        self.send(&self.owner, Method::POST, &path, Some(body))
            .await
    }

    async fn regroup(&self, prompt: &Value, body: Value) -> (StatusCode, Value) {
        let path = format!("/prompts/{}", id(prompt));
        self.send(&self.owner, Method::PATCH, &path, Some(body))
            .await
    }

    /// The stored row of a prompt, as the sampling of answers reads it.
    async fn row(&self, of: &Value) -> prompt::Model {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let app = self.database.app().await;
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        let rows = prompts_of(&txn, self.project).await.expect("the prompts");
        let found = rows.into_iter().find(|row| row.id.to_string() == id(of));
        found.expect("the prompt is stored")
    }
}

fn id(prompt: &Value) -> &str {
    prompt["id"].as_str().unwrap_or_default()
}

#[tokio::test]
async fn a_variant_joins_its_group_and_is_asked_in_its_own_language() {
    let server = server().await;
    let prompt = server.add(ENGLISH).await;
    assert_eq!(
        (
            &prompt["language"],
            &prompt["languageSetBy"],
            &prompt["parentId"]
        ),
        (&json!("en"), &json!("worked_out"), &Value::Null)
    );

    let (status, german) = server.variant(&prompt, json!({ "text": GERMAN })).await;
    assert_eq!(status, StatusCode::CREATED, "{german}");
    let seen = (
        &german["parentId"],
        &german["language"],
        &german["country"],
        &german["source"],
    );
    let expected = (&prompt["id"], &json!("de"), &json!("DE"), &json!("person"));
    assert_eq!(seen, expected, "a German variant goes to the German market");
    let asked = question(&server.row(&german).await, "test-model", Mode::Fast);
    assert_eq!(
        (asked.prompt.as_str(), asked.market),
        (GERMAN, Market::new("DE", "de")),
        "a German variant is asked in German"
    );

    let body = json!({ "text": "Salon booking app with text reminders", "country": "us" });
    let (status, other) = server.variant(&german, body).await;
    assert_eq!(status, StatusCode::CREATED, "{other}");
    assert_eq!(
        (&other["parentId"], &other["country"]),
        (&prompt["id"], &json!("US")),
        "a variant of a variant joins the group of its prompt"
    );
    let (status, again) = server.variant(&prompt, json!({ "text": GERMAN })).await;
    assert_eq!(
        (status, &again["code"]),
        (StatusCode::CONFLICT, &json!("prompt_saved"))
    );
    let missing = json!({ "id": "00000000-0000-0000-0000-000000000001" });
    let (status, _) = server.variant(&missing, json!({ "text": "Another" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let body = json!({ "text": "Salon app", "country": "FR" });
    let (status, refused) = server.variant(&prompt, body).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("unknown_market"))
    );
}

#[tokio::test]
async fn a_prompt_moves_into_a_group_and_out_again() {
    let server = server().await;
    let first = server.add(ENGLISH).await;
    let second = server.add("Salon booking app with deposits").await;
    let third = server.add("Cheapest salon booking app").await;

    let (status, moved) = server
        .regroup(&second, json!({ "parentId": first["id"] }))
        .await;
    assert_eq!((status, &moved["parentId"]), (StatusCode::OK, &first["id"]));

    let refusals = [
        (
            &first,
            &second,
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_group",
        ),
        (
            &third,
            &third,
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_group",
        ),
        (&first, &third, StatusCode::CONFLICT, "has_variants"),
    ];
    for (prompt, under, status, code) in refusals {
        let body = json!({ "parentId": under["id"] });
        let (seen, refused) = server.regroup(prompt, body).await;
        assert_eq!(
            (seen, refused["code"].as_str()),
            (status, Some(code)),
            "{refused}"
        );
    }

    let (status, alone) = server.regroup(&second, json!({ "parentId": null })).await;
    assert_eq!((status, &alone["parentId"]), (StatusCode::OK, &Value::Null));
    let (status, kept) = server.regroup(&third, json!({ "enabled": false })).await;
    assert_eq!((status, &kept["parentId"]), (StatusCode::OK, &Value::Null));
}

#[tokio::test]
async fn the_language_is_found_on_save_unless_a_person_sets_it() {
    let server = server().await;
    let body = json!({ "lines": "Wo finde ich einen Friseur mit Online-Buchung?\nWhich salon app takes deposits?" });
    let (status, report) = server
        .send(&server.owner, Method::POST, "/prompts/paste", Some(body))
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let (_, listed) = server
        .send(&server.owner, Method::GET, "/prompts", None)
        .await;
    let prompts = listed["prompts"].as_array().cloned().unwrap_or_default();
    let mut languages: Vec<String> = prompts
        .iter()
        .map(|one| format!("{} {}", one["language"], one["languageSetBy"]))
        .collect();
    languages.sort();
    assert_eq!(
        languages,
        [
            "\"de\" \"worked_out\"",
            "\"en\" \"worked_out\"",
            "\"en\" \"worked_out\""
        ],
        "the two pasted and the prompt the project had"
    );
    let worked_out = json!("worked_out");

    let prompt = server.add("Salon app reviews").await;
    assert_eq!(
        prompt["language"], "en",
        "no clear language keeps the market's"
    );
    let (_, reworded) = server
        .regroup(
            &prompt,
            json!({ "text": "Quelle est la meilleure application pour un salon ?" }),
        )
        .await;
    assert_eq!(reworded["language"], "fr", "a new text is read again");
    let (_, chosen) = server
        .regroup(&prompt, json!({ "language": "pt-br" }))
        .await;
    assert_eq!(
        (&chosen["language"], &chosen["languageSetBy"]),
        (&json!("pt-BR"), &json!("person"))
    );
    let (_, kept) = server
        .regroup(
            &prompt,
            json!({ "text": "Welche App ist die beste für einen Salon?" }),
        )
        .await;
    assert_eq!(kept["language"], "pt-BR", "a language set by hand stays");
    let (_, again) = server.regroup(&prompt, json!({ "language": null })).await;
    assert_eq!(
        (&again["language"], &again["languageSetBy"]),
        (&json!("de"), &worked_out)
    );
    let (status, refused) = server
        .regroup(&prompt, json!({ "language": "German!" }))
        .await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("invalid_language"))
    );
}

#[tokio::test]
async fn a_translation_comes_back_as_drafts_a_person_saves() {
    let server = server().await;
    let prompt = server.add(ENGLISH).await;
    let (_, before) = server
        .send(&server.owner, Method::GET, "/prompts", None)
        .await;
    let (status, refused) = server.translate(&prompt, &["de"]).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &json!("no_writing_model"))
    );
    server.drafted_by("fake-translator").await;
    for languages in [&[][..], &["en"][..], &["not a language"][..]] {
        let (status, _) = server.translate(&prompt, languages).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{languages:?}");
    }
    assert!(
        server.model.asked().is_empty(),
        "nothing is asked of a wrong list"
    );

    let (status, drafts) = server.translate(&prompt, &["de", "fr", "en", "de"]).await;
    assert_eq!(status, StatusCode::OK, "{drafts}");
    let expected = json!({ "drafts": [
        { "language": "de", "text": GERMAN },
        { "language": "fr", "text": "Quelle application de réservation pour salons envoie des rappels par SMS ?" },
    ] });
    assert_eq!(
        drafts, expected,
        "in the order asked, the prompt's own language left out"
    );
    let asked = server.model.asked();
    let question = asked[0].messages[1].content.clone();
    assert_eq!(
        (asked[0].model.as_deref(), question),
        (
            Some("fake-translator"),
            format!("Translate from the language en into the languages de, fr:\n{ENGLISH}")
        )
    );
    let (_, listed) = server
        .send(&server.owner, Method::GET, "/prompts", None)
        .await;
    assert_eq!(listed["prompts"], before["prompts"], "nothing is saved");

    let edited = format!("{GERMAN} Mit Erinnerung");
    let body = json!({ "text": edited, "language": "de", "translated": true });
    let (status, saved) = server.variant(&prompt, body).await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");
    assert_eq!(
        (&saved["source"], &saved["country"], &saved["languageSetBy"]),
        (&json!("translated"), &json!("DE"), &json!("person"))
    );

    let (status, refused) = server.translate(&prompt, &["fr"]).await;
    assert_eq!(
        (status, &refused["code"], &refused["message"]),
        (
            StatusCode::BAD_GATEWAY,
            &json!("model_refused"),
            &json!("I can't translate this prompt.")
        )
    );
    let (_, cost) = server.send(&server.owner, Method::GET, "/cost", None).await;
    let translations = cost["byKind"].as_array().and_then(|kinds| {
        kinds
            .iter()
            .find(|kind| kind["kind"] == "translate")
            .cloned()
    });
    assert_eq!(
        translations.map(|kind| kind["calls"].clone()),
        Some(json!(2)),
        "{cost}"
    );
}
