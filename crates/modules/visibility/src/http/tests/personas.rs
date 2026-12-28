// SPDX-License-Identifier: Apache-2.0
//! Personas: added, written anew, a name once per project, and a prompt asked as one.

use axum::http::{Method, StatusCode};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::json;

#[tokio::test]
async fn a_persona_is_added_renamed_and_given_to_a_prompt() {
    let server = super::server().await;
    let owner = &server.owner;
    let body = json!({ "name": "Front desk manager", "role": "Books the chairs of four stylists", "need": " " });
    let (status, saved) = server
        .send(owner, Method::POST, "/personas", Some(body))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["need"], json!(null), "an empty trait is left out");
    let id = saved["id"].as_str().expect("an id").to_owned();
    let again = json!({ "name": "front DESK manager" });
    let (status, _) = server
        .send(owner, Method::POST, "/personas", Some(again))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "a name once per project");
    let renamed =
        json!({ "id": id, "name": "Salon receptionist", "budget": "Up to 50 US dollars a month" });
    let (status, changed) = server
        .send(owner, Method::POST, "/personas", Some(renamed))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(
        (
            changed["id"].as_str(),
            changed["name"].as_str(),
            changed["role"].as_str()
        ),
        (Some(id.as_str()), Some("Salon receptionist"), None)
    );
    let unknown = json!({ "id": "00000000-0000-0000-0000-000000000001", "name": "Nobody" });
    let (status, _) = server
        .send(owner, Method::POST, "/personas", Some(unknown))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, listed) = server.send(owner, Method::GET, "/personas", None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let names: Vec<&str> = listed["personas"]
        .as_array()
        .expect("personas")
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(
        names,
        ["Salon owner", "Salon receptionist"],
        "the oldest first"
    );
    let taken = json!({ "id": id, "name": "Salon Owner" });
    let (status, _) = server
        .send(owner, Method::POST, "/personas", Some(taken))
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a rename onto another persona's name"
    );
    let prompt = json!({ "text": "Which booking app suits a small salon?", "personaId": id });
    let (status, added) = server
        .send(owner, Method::POST, "/prompts", Some(prompt))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert_eq!(added["personaId"].as_str(), Some(id.as_str()));
}

#[tokio::test]
async fn another_workspace_sees_and_saves_no_persona() {
    let server = super::server().await;
    let stranger = operator_of(&two_workspaces()[1]);
    let (status, _) = server.send(&stranger, Method::GET, "/personas", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let body = json!({ "name": "Front desk manager" });
    let (status, _) = server
        .send(&stranger, Method::POST, "/personas", Some(body))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, listed) = server
        .send(&server.owner, Method::GET, "/personas", None)
        .await;
    let names: Vec<&str> = listed["personas"]
        .as_array()
        .expect("personas")
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(
        names,
        ["Salon owner"],
        "only the persona the project began with"
    );
}
