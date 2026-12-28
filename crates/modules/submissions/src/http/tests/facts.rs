// SPDX-License-Identifier: Apache-2.0
//! The facts of the profile repository: read from GitHub, kept only for the repository the profile still names.

use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::principal::Role;
use ever_pinler_source_control_api::RepositoryFacts;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::links::person_of;
use super::{server, the_profile};

const NEXT: &str = "https://github.com/example-org/pg-bridge-next";

/// What the made-up host says of every repository, as the old test's host said it.
fn made_up_facts() -> RepositoryFacts {
    RepositoryFacts {
        created_at: Some("2025-06-01T00:00:00Z".to_owned()),
        stars: Some(42),
        forks: Some(3),
        license: Some("MIT".to_owned()),
        archived: Some(false),
        release_count: Some(2),
        first_release_at: Some("2026-02-01T00:00:00Z".to_owned()),
        pushed_at: Some("2026-02-20T00:00:00Z".to_owned()),
    }
}

fn message(answer: &(StatusCode, Value)) -> (StatusCode, Option<&str>) {
    (answer.0, answer.1["message"].as_str())
}

fn moved_to(repository: &str) -> Value {
    let mut profile = the_profile();
    profile["repositoryUrl"] = json!(repository);
    profile
}

#[tokio::test]
async fn the_facts_of_the_repository_are_read_and_kept_with_the_profile() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let profile = format!("/v1/projects/{}/profile", project.uuid());
    let facts = format!("{profile}/facts");
    let read = async || {
        server
            .send(&caller, Method::POST, &facts, Some(json!({})))
            .await
    };

    let none = read().await;
    let sentence = "This project has no product profile yet.";
    assert_eq!(message(&none), (StatusCode::NOT_FOUND, Some(sentence)));
    let mut without = the_profile();
    without["repositoryUrl"] = Value::Null;
    server
        .send(&caller, Method::PUT, &profile, Some(without))
        .await;
    let sentence = "Add a GitHub repository to the profile before reading its facts.";
    assert_eq!(
        message(&read().await),
        (StatusCode::CONFLICT, Some(sentence))
    );

    let (_, saved) = server
        .send(&caller, Method::PUT, &profile, Some(the_profile()))
        .await;
    let unknown = read().await;
    let sentence = "GitHub has no public repository at https://github.com/example-org/pg-bridge.";
    assert_eq!(message(&unknown), (StatusCode::NOT_FOUND, Some(sentence)));
    server.source.set_reachable(false);
    let away = read().await;
    let sentence = "GitHub could not be reached.";
    assert_eq!(message(&away), (StatusCode::BAD_GATEWAY, Some(sentence)));
    server.source.set_reachable(true);

    server.source.show_facts(Some(made_up_facts()));
    let (status, found) = read().await;
    assert_eq!(status, StatusCode::OK, "{found}");
    let kept = &found["facts"];
    let shown = (
        &kept["stars"],
        &kept["license"],
        &kept["releaseCount"],
        &kept["firstReleaseAt"],
    );
    assert_eq!(
        shown,
        (
            &json!(42),
            &json!("MIT"),
            &json!(2),
            &json!("2026-02-01T00:00:00Z")
        )
    );
    assert_eq!(found["factsReadAt"], "2026-03-02T09:00:00.000Z");
    assert_eq!(
        found["revision"], saved["revision"],
        "facts change no revision"
    );
    let (_, again) = server.send(&caller, Method::GET, &profile, None).await;
    assert_eq!(again["facts"], found["facts"]);

    let stranger = operator_of(&birch);
    let elsewhere = server
        .send(&stranger, Method::POST, &facts, Some(json!({})))
        .await;
    let sentence = "Project was not found.";
    assert_eq!(message(&elsewhere), (StatusCode::NOT_FOUND, Some(sentence)));
    let viewer = person_of(&acme, Role::Viewer);
    let request = Request::builder().method(Method::POST).uri(&facts);
    let (status, _) = server
        .send_built(&viewer, request, Some(json!({})), true)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a viewer reads no facts");
}

#[tokio::test]
async fn facts_of_a_repository_the_profile_left_are_not_kept() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let profile = format!("/v1/projects/{}/profile", project.uuid());
    let facts = format!("{profile}/facts");
    server
        .send(&caller, Method::PUT, &profile, Some(the_profile()))
        .await;
    server.source.show_facts(Some(made_up_facts()));
    server
        .send(&caller, Method::POST, &facts, Some(json!({})))
        .await;

    let (_, renamed) = server
        .send(&caller, Method::PUT, &profile, Some(moved_to(NEXT)))
        .await;
    assert_eq!(
        renamed["facts"],
        Value::Null,
        "a new repository forgets the old facts"
    );
    server
        .send(&caller, Method::PUT, &profile, Some(the_profile()))
        .await;

    let pause = server.source.pause_facts();
    let reading = server.send(&caller, Method::POST, &facts, Some(json!({})));
    let moving = async {
        pause.reached.notified().await;
        let moved = server
            .send(&caller, Method::PUT, &profile, Some(moved_to(NEXT)))
            .await;
        pause.go_on.notify_one();
        moved
    };
    let (read, moved) = tokio::join!(reading, moving);
    assert_eq!(moved.0, StatusCode::OK, "{}", moved.1);
    let sentence = "The repository changed while its facts were read. Read them again.";
    assert_eq!(message(&read), (StatusCode::CONFLICT, Some(sentence)));
    let (_, after) = server.send(&caller, Method::GET, &profile, None).await;
    assert_eq!(
        (&after["repositoryUrl"], &after["facts"]),
        (&json!(NEXT), &Value::Null)
    );
}
