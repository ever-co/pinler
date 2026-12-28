// SPDX-License-Identifier: Apache-2.0
//! Intent and stage on recorded answers of the writing model: labelled after a save, set by hand, labelled again after a
//! new text, left waiting without a model or after a refusal, and the agreement with fifty prompts labelled by hand.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{JobId, SystemIds};
use ever_pinler_core::name::JobKind;
use ever_pinler_jobs::{Job, JobHandler as _};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Server, server_with};
use crate::VisibilityModule;
use crate::labelling::LabelPrompts;

/// A reply of the writing model with these labels, in the order of the list it was given.
fn labelled(labels: &[(&str, &str)]) -> Value {
    let lines: Vec<Value> = labels
        .iter()
        .enumerate()
        .map(|(at, (intent, stage))| json!({ "n": at + 1, "intent": intent, "stage": stage }))
        .collect();
    let text = json!({ "labels": lines }).to_string();
    json!({ "reply": { "text": text, "model": "fake-labeller" } })
}

impl Server {
    /// Runs the labelling of the project once, as its job does.
    async fn label(&self) {
        let job = Job {
            id: JobId::new(&SystemIds),
            kind: JobKind::from_static("label-prompts"),
            workspace: Some(two_workspaces()[0].id),
            record: Some(self.project),
            attempt: 1,
            queued_at: TEST_NOW,
        };
        let cx = self.host.context(&VisibilityModule);
        LabelPrompts
            .run(&cx, &job)
            .await
            .expect("the labelling ran");
    }

    async fn paste_lines(&self, lines: &str) {
        let body = json!({ "lines": lines });
        let (status, report) = self
            .send(&self.owner, Method::POST, "/prompts/paste", Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "{report}");
    }

    /// The prompts listed with this query, by text.
    async fn prompts_where(&self, query: &str) -> Vec<Value> {
        let path = format!("/prompts{query}");
        let (status, listed) = self.send(&self.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed["prompts"].as_array().cloned().unwrap_or_default()
    }

    async fn prompt(&self, text: &str) -> Value {
        let found = self
            .prompts_where("")
            .await
            .into_iter()
            .find(|one| one["text"] == text);
        found.unwrap_or_else(|| panic!("no prompt {text}"))
    }

    async fn change(&self, prompt: &Value, body: Value) -> (StatusCode, Value) {
        let path = format!("/prompts/{}", prompt["id"].as_str().unwrap_or_default());
        self.send(&self.owner, Method::PATCH, &path, Some(body))
            .await
    }

    /// The text of the last list the model was asked to label.
    fn last_list(&self) -> String {
        let asked = self.model.asked();
        let last = asked.last().expect("the model was asked");
        last.messages
            .last()
            .map_or_else(String::new, |message| message.content.clone())
    }
}

/// The intent and the stage of a listed prompt, each with who set it.
fn labels_of(prompt: &Value) -> [&Value; 4] {
    [
        &prompt["intent"],
        &prompt["intentSetBy"],
        &prompt["stage"],
        &prompt["stageSetBy"],
    ]
}

#[tokio::test]
async fn saved_prompts_are_labelled_by_the_writing_model_and_a_person_has_the_last_word() {
    let recorded = json!({ "answers": [
        labelled(&[("compare", "consideration"), ("learn", "awareness")]),
        labelled(&[("use", "retention")]),
    ] });
    let server = server_with(&recorded.to_string()).await;
    server.judged_by("fake-labeller").await;
    let (first, second) = (
        "Acme Booking vs Birch Schedule",
        "How do salons cut down on no-shows?",
    );
    server.paste_lines(&format!("{first}\n{second}")).await;
    let queued = server.host.jobs();
    assert!(
        queued
            .iter()
            .any(|job| job.kind.as_str() == "label-prompts" && job.record == Some(server.project))
    );
    let waiting = server.prompt(first).await;
    assert_eq!(labels_of(&waiting), [&Value::Null; 4]);

    server.label().await;
    let asked = server.model.asked();
    let last = asked.last().expect("the model was asked");
    assert_eq!(last.model.as_deref(), Some("fake-labeller"));
    assert!(
        server
            .last_list()
            .ends_with(&format!("1. {first}\n2. {second}\n")),
        "{}",
        server.last_list()
    );
    let compared = server.prompt(first).await;
    assert_eq!(
        labels_of(&compared),
        [
            &json!("compare"),
            &json!("worked_out"),
            &json!("consideration"),
            &json!("worked_out")
        ]
    );
    let learned = server.prompt(second).await;
    assert_eq!(
        (&learned["intent"], &learned["stage"]),
        (&json!("learn"), &json!("awareness"))
    );

    let (status, by_hand) = server
        .change(&compared, json!({ "intent": "choose" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{by_hand}");
    assert_eq!(
        (&by_hand["intent"], &by_hand["intentSetBy"]),
        (&json!("choose"), &json!("person"))
    );
    let new_text = "Acme Booking or Birch Schedule for a salon?";
    let (status, rewritten) = server.change(&by_hand, json!({ "text": new_text })).await;
    assert_eq!(status, StatusCode::OK, "{rewritten}");
    assert_eq!(
        labels_of(&rewritten),
        [
            &json!("choose"),
            &json!("person"),
            &Value::Null,
            &Value::Null
        ]
    );
    let (status, refused) = server.change(&learned, json!({ "stage": "later" })).await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("invalid_stage"))
    );

    server.label().await;
    assert!(
        server.last_list().ends_with(&format!("1. {new_text}\n")),
        "only the waiting prompt is sent: {}",
        server.last_list()
    );
    let relabelled = server.prompt(new_text).await;
    assert_eq!(
        labels_of(&relabelled),
        [
            &json!("choose"),
            &json!("person"),
            &json!("retention"),
            &json!("worked_out")
        ]
    );

    let learners = server.prompts_where("?intent=learn").await;
    assert_eq!(learners.len(), 1);
    assert_eq!(learners[0]["text"], second);
    let buyers = server.prompts_where("?stage=retention").await;
    assert_eq!(buyers.len(), 1);
    assert_eq!(buyers[0]["text"], new_text);

    let (status, again) = server.change(&relabelled, json!({ "intent": null })).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(
        (&again["intent"], &again["intentSetBy"]),
        (&Value::Null, &Value::Null)
    );
}

#[tokio::test]
async fn prompts_wait_without_a_writing_model_and_after_a_refusal() {
    let recorded = json!({ "answers": [{ "refusal": { "person": "I do not label questions." } }] });
    let server = server_with(&recorded.to_string()).await;
    let text = "Best salon booking app for a two-chair salon";
    server.paste_lines(text).await;
    server.label().await;
    assert_eq!(server.model.asked().len(), 0, "no model was chosen");

    server.drafted_by("fake-writer").await;
    server.label().await;
    assert_eq!(server.model.asked().len(), 0, "a draft chooses none");

    server.judged_by("fake-labeller").await;
    server.label().await;
    assert_eq!(server.model.asked().len(), 1);
    let waiting = server.prompt(text).await;
    assert_eq!(labels_of(&waiting), [&Value::Null; 4]);
}

/// The fifty prompts labelled by hand.
#[derive(Debug, Deserialize)]
struct LabelledSet {
    prompts: Vec<HandLabels>,
}

#[derive(Debug, Deserialize)]
struct HandLabels {
    prompt: String,
    intent: String,
    stage: String,
}

#[tokio::test]
async fn the_model_agrees_with_fifty_prompts_labelled_by_hand() {
    let set: LabelledSet = serde_json::from_str(include_str!("../../../fixtures/intent-set.json"))
        .expect("the labelled set");
    assert_eq!(set.prompts.len(), 50);
    let server = server_with(include_str!("../../../fixtures/intent-labels.json")).await;
    server.judged_by("fake-labeller").await;
    let lines: Vec<&str> = set.prompts.iter().map(|one| one.prompt.as_str()).collect();
    server.paste_lines(&lines.join("\n")).await;
    server.label().await;
    let list = server.last_list();
    assert!(list.contains(&format!("1. {}\n", lines[0])), "{list}");
    assert!(list.ends_with(&format!("50. {}\n", lines[49])), "{list}");

    let listed = server.prompts_where("").await;
    let (mut intents, mut stages) = (0, 0);
    for hand in &set.prompts {
        let found = listed
            .iter()
            .find(|one| one["text"] == hand.prompt.as_str());
        let model = found.unwrap_or_else(|| panic!("no prompt {}", hand.prompt));
        intents += usize::from(model["intent"] == hand.intent.as_str());
        stages += usize::from(model["stage"] == hand.stage.as_str());
    }
    assert!(intents * 100 >= 85 * 50, "{intents} of 50 intents agree");
    assert!(stages * 100 >= 85 * 50, "{stages} of 50 stages agree");
    assert_eq!((intents, stages), (46, 44));
}
