// SPDX-License-Identifier: Apache-2.0
//! The two routes answer what the old ones answered, case by case, over the same answers.

use axum::http::StatusCode;
use serde_json::Value;

use crate::support::{Running, start};
use crate::world::{self, DEFINITIONS, MORE, ROUTES};

fn read(text: &str) -> Value {
    serde_json::from_str(text).expect("a recorded file")
}

/// The definition the old routes were recorded with, as its file was written.
fn source_availability() -> String {
    let recorded = read(DEFINITIONS);
    let first = &recorded["cases"][0]["input"][0];
    first["files"]["report.json"]
        .as_str()
        .expect("the file of the old test")
        .to_owned()
}

/// Asks one recorded case and compares the answer: the status, the header that keeps it out of caches, and the body,
/// or the sentence of a refusal.
async fn ask(running: &Running, input: &Value, output: &Value, name: &str) {
    let path = input["path"].as_str().expect("a path");
    let path = match input["query"].as_str() {
        Some(query) => format!("{path}?{query}"),
        None => path.to_owned(),
    };
    let answer = running.get(input["as"].as_str(), &path).await;
    let status = output["status"].as_u64().expect("a status");
    assert_eq!(
        u64::from(answer.status.as_u16()),
        status,
        "{name}: {}",
        answer.body
    );
    if answer.status == StatusCode::UNAUTHORIZED {
        return;
    }
    assert_eq!(answer.cache.as_deref(), output["cache"].as_str(), "{name}");
    let wanted = &output["body"];
    if answer.status.is_success() {
        assert_eq!(answer.body, *wanted, "{name}");
    } else {
        assert_eq!(answer.body["message"], wanted["message"], "{name}");
    }
}

#[tokio::test]
async fn the_routes_answer_every_recorded_case() {
    let file = source_availability();
    let running = start(&[("source-availability.json", &file)]).await;
    let recorded = read(ROUTES);
    let cases = recorded["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 85);
    let mut moved = false;
    for case in cases {
        let input = &case["input"][0];
        let name = input["name"].as_str().expect("a name");
        if let Some(before) = input.get("before") {
            let project = before["move"].as_str().expect("a project");
            world::move_project(
                &running.projects,
                project,
                before["to"].as_str().expect("a tenant"),
            );
            moved = true;
        } else if moved && input.get("from").is_none() {
            world::move_project(&running.projects, "observed gaps", "alpha");
            moved = false;
        }
        ask(&running, input, &case["output"], name).await;
    }
}

#[tokio::test]
async fn seven_definitions_list_and_group_as_they_did() {
    let recorded = read(MORE);
    let mut files = vec![("source-availability.json".to_owned(), source_availability())];
    for definition in recorded["definitions"].as_array().expect("definitions") {
        let id = definition["id"].as_str().expect("an id");
        files.push((format!("{id}.json"), definition.to_string()));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let running = start(&files).await;
    let world = read(world::WORLD);
    for case in recorded["cases"].as_array().expect("cases") {
        let input = &case["input"][0];
        let name = input["name"].as_str().expect("a name");
        let projects = world["projects"].as_array().expect("projects");
        let project = projects
            .iter()
            .find(|one| one["name"] == input["project"])
            .expect("a project");
        let id = project["id"].as_str().expect("an id");
        let path = if input["method"] == "list" {
            format!("/v1/projects/{id}/reports")
        } else {
            let report = input["reportId"].as_str().expect("a report");
            let limit = input["limit"].as_str().expect("a limit");
            let evidence = input["evidenceLimit"].as_str().expect("an evidence limit");
            format!("/v1/projects/{id}/reports/{report}?limit={limit}&evidenceLimit={evidence}")
        };
        let answer = running.get(input["tenant"].as_str(), &path).await;
        assert_eq!(answer.status, StatusCode::OK, "{name}: {}", answer.body);
        assert_eq!(answer.body, case["output"], "{name}");
    }
}
