// SPDX-License-Identifier: Apache-2.0
//! Prompts: a paste with its report, one added, changed and turned off, and the plan's number.

use axum::http::{Method, StatusCode};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::Server;

impl Server {
    async fn prompts(&self) -> Value {
        let (status, listed) = self.send(&self.owner, Method::GET, "/prompts", None).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed
    }

    async fn paste(&self, lines: &[String]) -> (StatusCode, Value) {
        let body = json!({ "lines": lines.join("\n"), "tags": ["pasted"] });
        self.send(&self.owner, Method::POST, "/prompts/paste", Some(body))
            .await
    }
}

fn lines(count: usize) -> Vec<String> {
    (1..=count)
        .map(|n| format!("which salon booking app number {n}"))
        .collect()
}

#[tokio::test]
async fn a_paste_of_120_lines_with_7_bad_ones_saves_113_and_names_the_7() {
    let server = super::server().await;
    let mut pasted = lines(113);
    pasted.insert(2, String::new());
    pasted.insert(7, "x".repeat(301));
    pasted.insert(12, "Best salon booking app".to_owned());
    pasted.insert(13, "best salon booking app 2026?".to_owned());
    pasted.insert(20, "Which salon booking app number 1!".to_owned());
    pasted.insert(30, "  ".to_owned());
    pasted.insert(40, "y".repeat(400));
    assert_eq!(pasted.len(), 120);
    let (status, report) = server.paste(&pasted).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["saved"], 113);
    let skipped: Vec<(u64, &str)> = report["skipped"]
        .as_array()
        .expect("lines left out")
        .iter()
        .map(|line| {
            (
                line["line"].as_u64().unwrap_or(0),
                line["reason"].as_str().unwrap_or(""),
            )
        })
        .collect();
    let expected = [
        (3, "empty"),
        (8, "too_long"),
        (13, "repeat"),
        (14, "repeat"),
        (21, "repeat"),
        (31, "empty"),
        (41, "too_long"),
    ];
    assert_eq!(skipped, expected);
    assert_eq!(
        report["skipped"][1]["sentence"],
        "Keep each question between 1 and 300 characters."
    );
    let listed = report["prompts"]["prompts"]
        .as_array()
        .expect("the prompts");
    assert_eq!(listed.len(), 114, "the prompt there was and the 113");
    let first = listed
        .iter()
        .find(|one| one["text"] == "which salon booking app number 1");
    let first = first.expect("the first line, as written");
    assert_eq!(first["tags"], json!(["pasted"]));
    assert_eq!(
        (first["country"].as_str(), first["asked"].as_bool()),
        (Some("US"), Some(true))
    );
    assert_eq!(report["prompts"]["asked"], 114);
}

#[tokio::test]
async fn the_lines_past_the_plans_number_are_left_out_and_named() {
    let server = super::server().await;
    let (status, report) = server.paste(&lines(250)).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(
        report["saved"], 199,
        "200 prompts are asked, and the project had one"
    );
    let skipped = report["skipped"].as_array().expect("lines left out");
    assert_eq!(skipped.len(), 51);
    assert_eq!(skipped[0]["line"], 200);
    assert_eq!(
        skipped[0]["sentence"],
        "The plan asks at most 200 prompts per project."
    );
    let one = json!({ "text": "one more prompt" });
    let (status, refused) = server
        .send(&server.owner, Method::POST, "/prompts", Some(one))
        .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("over_cap"))
    );
}

#[tokio::test]
async fn a_prompt_is_added_changed_and_turned_off() {
    let server = super::server().await;
    let body = json!({ "text": "  Which   app books salons?  ", "tags": ["pricing", "pricing ", "brand"] });
    let (status, added) = server
        .send(&server.owner, Method::POST, "/prompts", Some(body))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert_eq!(added["text"], "Which app books salons?");
    assert_eq!(added["tags"], json!(["brand", "pricing"]));
    assert_eq!(added["source"], "person");
    let id = added["id"].as_str().expect("an id").to_owned();
    let again = json!({ "text": "which app books salons" });
    let (status, refused) = server
        .send(&server.owner, Method::POST, "/prompts", Some(again))
        .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("prompt_saved"))
    );
    let elsewhere = json!({ "text": "which app books salons", "country": "FR" });
    let (status, _) = server
        .send(&server.owner, Method::POST, "/prompts", Some(elsewhere))
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "FR is no market of the project"
    );
    let change = json!({ "text": "Which app books hair salons?", "enabled": false, "tags": [] });
    let path = format!("/prompts/{id}");
    let (status, changed) = server
        .send(&server.owner, Method::PATCH, &path, Some(change))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(
        (changed["enabled"].as_bool(), changed["asked"].as_bool()),
        (Some(false), Some(false))
    );
    assert_eq!(changed["tags"], json!([]));
    let taken = json!({ "text": "best salon booking app" });
    let (status, _) = server
        .send(&server.owner, Method::PATCH, &path, Some(taken))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "another prompt has this text");
    let persona = json!({ "personaId": "00000000-0000-0000-0000-000000000001" });
    let (status, _) = server
        .send(&server.owner, Method::PATCH, &path, Some(persona))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let listed = server.prompts().await;
    assert_eq!(
        (listed["cap"].as_u64(), listed["asked"].as_u64()),
        (Some(200), Some(1))
    );
}

#[tokio::test]
async fn another_workspace_sees_and_changes_no_prompt() {
    let server = super::server().await;
    let stranger = operator_of(&two_workspaces()[1]);
    let (status, _) = server.send(&stranger, Method::GET, "/prompts", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let body = json!({ "lines": "a prompt of nobody" });
    let (status, _) = server
        .send(&stranger, Method::POST, "/prompts/paste", Some(body))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let listed = server.prompts().await;
    let id = listed["prompts"][0]["id"]
        .as_str()
        .expect("an id")
        .to_owned();
    let path = format!("/prompts/{id}");
    let (status, _) = server
        .send(
            &stranger,
            Method::PATCH,
            &path,
            Some(json!({ "enabled": false })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(server.prompts().await["prompts"][0]["enabled"], true);
}
