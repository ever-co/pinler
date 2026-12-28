// SPDX-License-Identifier: Apache-2.0
//! Preparing an entry against the destination as it is now, changing its draft, and preparing it again.

use axum::http::{Method, StatusCode};
use ever_pinler_core::principal::Principal;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::source::LIST;
use super::{Server, server, the_profile};

/// The made-up list on GitHub.
const LIST_ID: &str = "github:example-org/awesome-databases";
/// The line the profile makes for it.
const LINE: &str =
    "[Pg Bridge](https://pg-bridge.example.com) - Query PostgreSQL databases from any MCP client.";

/// A project of a workspace with its profile, and the address of its entries.
async fn with_profile(server: &Server) -> (Principal, ProjectId, String) {
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let profile = format!("/v1/projects/{}/profile", project.uuid());
    let (status, saved) = server
        .send(&caller, Method::PUT, &profile, Some(the_profile()))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let entries = format!("/v1/projects/{}/submissions", project.uuid());
    (caller, project, entries)
}

fn sentence(answer: &Value) -> Option<&str> {
    answer["message"].as_str()
}

#[tokio::test]
async fn an_entry_is_prepared_against_the_list_as_it_is_now() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let bare = server.project(&acme);
    let path = format!("/v1/projects/{}/submissions", bare.uuid());
    let asked = json!({ "destinationId": LIST_ID });
    let (status, refused) = server
        .send(&caller, Method::POST, &path, Some(asked.clone()))
        .await;
    assert_eq!(
        (status, sentence(&refused)),
        (
            StatusCode::NOT_FOUND,
            Some("This project has no product profile yet.")
        )
    );

    let (caller, _, entries) = with_profile(&server).await;
    let unknown = json!({ "destinationId": "directory:nowhere" });
    let (status, refused) = server
        .send(&caller, Method::POST, &entries, Some(unknown))
        .await;
    assert_eq!(
        (status, sentence(&refused)),
        (StatusCode::NOT_FOUND, Some("Destination was not found."))
    );

    let chosen = json!({ "destinationId": LIST_ID, "section": "Relational" });
    let (status, prepared) = server
        .send(&caller, Method::POST, &entries, Some(chosen.clone()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{prepared}");
    assert_eq!(prepared["state"], "draft");
    assert_eq!(prepared["destinationId"], LIST_ID);
    assert_eq!(prepared["destinationRevision"], 3);
    assert_eq!(prepared["section"], "Relational");
    assert_eq!(prepared["problems"], json!([]), "{prepared}");
    assert_eq!(prepared["sections"], json!(["Relational", "Graphs"]));
    assert_eq!(prepared["change"]["file"], "README.md");
    assert_eq!(prepared["change"]["entry"], format!("- {LINE}"));
    assert_eq!(prepared["change"]["base"]["sha"], "a1b2c3d");
    assert_eq!(prepared["destination"]["name"], "Awesome Databases");
    assert_eq!(server.source.asked(), ["file", "mentions"]);

    let id = prepared["id"].as_str().unwrap_or_default();
    let (_, read) = server
        .send(&caller, Method::GET, &format!("{entries}/{id}"), None)
        .await;
    let event = &read["events"][0];
    assert_eq!(event["kind"], "prepared");
    assert_eq!(event["state"], "draft");
    let detail = &event["detail"];
    assert_eq!(detail["contentHash"], prepared["contentHash"]);
    assert_eq!(detail["problems"], 0);
    assert_eq!(
        detail["earlierPullRequests"][0]["url"],
        "https://github.com/example-org/awesome-databases/pull/7"
    );
    assert_eq!(
        detail["earlierPullRequests"][0]["title"],
        "Add example-org/pg-bridge"
    );
    assert_eq!(detail["linkedLists"], json!(["example-org/awesome-go"]));

    let (status, again) = server
        .send(&caller, Method::POST, &entries, Some(chosen))
        .await;
    assert_eq!(
        (status, sentence(&again)),
        (
            StatusCode::CONFLICT,
            Some(
                "Awesome Databases already has an open submission for this product. Open it instead of preparing a new one."
            )
        )
    );
}

#[tokio::test]
async fn a_request_key_gives_the_entry_it_made() {
    let server = server().await;
    let (caller, _, entries) = with_profile(&server).await;
    let asked = json!({ "destinationId": "directory:example" });
    let (status, first) = server
        .send_keyed(&caller, &entries, "prepare-1", asked.clone())
        .await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, again) = server
        .send_keyed(&caller, &entries, "prepare-1", asked)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    assert_eq!(again["id"], first["id"]);
    assert!(
        server.source.asked().is_empty(),
        "a directory without a list reads no repository"
    );

    let other = json!({ "destinationId": LIST_ID });
    let (status, refused) = server
        .send_keyed(&caller, &entries, "prepare-1", other)
        .await;
    assert_eq!(
        (status, sentence(&refused)),
        (
            StatusCode::CONFLICT,
            Some("This idempotency key belongs to another request.")
        )
    );
    let (_, listed) = server.send(&caller, Method::GET, &entries, None).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn a_draft_is_changed_and_prepared_again() {
    let server = server().await;
    let (caller, _, entries) = with_profile(&server).await;
    let chosen = json!({ "destinationId": LIST_ID, "section": "Relational" });
    let (_, prepared) = server
        .send(&caller, Method::POST, &entries, Some(chosen))
        .await;
    let id = prepared["id"].as_str().unwrap_or_default();
    let entry = format!("{entries}/{id}");

    let broken = json!({ "entry": "Two\nlines" });
    let (status, refused) = server
        .send(&caller, Method::PATCH, &entry, Some(broken))
        .await;
    assert_eq!(
        (status, sentence(&refused)),
        (StatusCode::BAD_REQUEST, Some("Keep the entry on one line."))
    );

    let line = "[Pg Bridge](https://pg-bridge.example.com) - Reads PostgreSQL for agents.";
    let written = json!({ "entry": line });
    let (status, edited) = server
        .send(&caller, Method::PATCH, &entry, Some(written))
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["entryOverride"], line);
    assert_eq!(edited["section"], "Relational");
    assert_eq!(edited["change"]["entry"], format!("- {line}"));
    assert_ne!(edited["contentHash"], prepared["contentHash"]);

    let hash = edited["contentHash"].clone();
    let (status, approved) = server
        .send(
            &caller,
            Method::POST,
            &format!("{entry}/approve"),
            Some(json!({ "contentHash": hash })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    let (status, refreshed) = server
        .send(&caller, Method::POST, &format!("{entry}/refresh"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    assert_eq!(
        refreshed["state"], "approved",
        "the same content keeps its approval"
    );
    assert_eq!(refreshed["approvedHash"], hash);

    let moved = LIST.replace("## Graphs", "## Graph stores");
    server.source.write_list(&moved);
    let (_, moved) = server
        .send(&caller, Method::POST, &format!("{entry}/refresh"), None)
        .await;
    assert_eq!(moved["sections"], json!(["Relational", "Graph stores"]));
    let back = json!({ "entry": null });
    let (_, generated) = server
        .send(&caller, Method::PATCH, &entry, Some(back))
        .await;
    assert_eq!(generated["entryOverride"], Value::Null);
    assert_eq!(generated["change"]["entry"], format!("- {LINE}"));
    assert_eq!(
        generated["state"], "draft",
        "a changed entry loses its approval"
    );
    assert_eq!(generated["approvedHash"], Value::Null);

    let (_, read) = server.send(&caller, Method::GET, &entry, None).await;
    let events = read["events"].as_array().cloned().unwrap_or_default();
    let kinds: Vec<&str> = events
        .iter()
        .filter_map(|event| event["kind"].as_str())
        .collect();
    assert_eq!(
        kinds,
        [
            "edited",
            "refreshed",
            "refreshed",
            "approved",
            "edited",
            "prepared"
        ]
    );
    assert_eq!(read["events"][0]["detail"]["changed"], true);
    assert_eq!(read["events"][2]["detail"]["changed"], false);
}

#[tokio::test]
async fn an_entry_that_cannot_be_read_or_was_sent_is_not_prepared_again() {
    let server = server().await;
    let (caller, _, entries) = with_profile(&server).await;
    server.source.set_reachable(false);
    let chosen = json!({ "destinationId": LIST_ID, "section": "Relational" });
    let (status, refused) = server
        .send(&caller, Method::POST, &entries, Some(chosen))
        .await;
    assert_eq!(
        (status, sentence(&refused)),
        (
            StatusCode::BAD_GATEWAY,
            Some("GitHub could not be reached.")
        )
    );
    let (_, listed) = server.send(&caller, Method::GET, &entries, None).await;
    assert_eq!(listed, json!([]), "nothing is kept of a failed preparation");

    let asked = json!({ "destinationId": "directory:example" });
    let (_, prepared) = server
        .send(&caller, Method::POST, &entries, Some(asked))
        .await;
    let id = prepared["id"].as_str().unwrap_or_default();
    let entry = format!("{entries}/{id}");
    let (status, _) = server
        .send(
            &caller,
            Method::POST,
            &format!("{entry}/skip"),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, refused) = server
        .send(&caller, Method::POST, &format!("{entry}/refresh"), None)
        .await;
    assert_eq!(
        (status, sentence(&refused)),
        (
            StatusCode::CONFLICT,
            Some("Only a submission that has not been sent can be prepared again.")
        )
    );
}

#[tokio::test]
async fn a_form_gets_its_words_and_a_description_of_its_own() {
    let server = server().await;
    let (caller, _, entries) = with_profile(&server).await;
    let asked = json!({ "destinationId": "directory:example" });
    let (status, prepared) = server
        .send(&caller, Method::POST, &entries, Some(asked))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{prepared}");
    assert_eq!(
        prepared["change"]["form"]["fields"],
        json!([
            { "name": "tagline", "text": "Query PostgreSQL databases from any MCP client.", "max": 60 },
            { "name": "description", "text": "A server that exposes read-only PostgreSQL queries.", "min": 20, "max": 200 },
        ])
    );
    assert_eq!(prepared["problems"], json!([]));
    assert_eq!(prepared["descriptionOverride"], json!(null));
    let entry = format!("{entries}/{}", prepared["id"].as_str().unwrap_or_default());

    let long = "Read-only PostgreSQL queries for any MCP client. ".repeat(5);
    let asked = json!({ "description": long });
    let (status, changed) = server
        .send(&caller, Method::PATCH, &entry, Some(asked))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(
        changed["problems"],
        json!([{
            "code": "entry-too-long",
            "message": "This form takes a description up to 200 characters. Write a shorter description for this destination before approving it.",
        }])
    );

    let own = "Ask PostgreSQL in plain words from your MCP client, without write access.";
    let (status, changed) = server
        .send(
            &caller,
            Method::PATCH,
            &entry,
            Some(json!({ "description": own })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["problems"], json!([]));
    assert_eq!(changed["descriptionOverride"], own);
    assert_eq!(changed["change"]["description"], own);
    assert_eq!(changed["change"]["form"]["fields"][1]["text"], own);
    assert_ne!(changed["contentHash"], prepared["contentHash"]);

    let back = json!({ "description": null });
    let (status, changed) = server
        .send(&caller, Method::PATCH, &entry, Some(back))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["descriptionOverride"], json!(null));
    assert_eq!(changed["change"].get("description"), None);
    assert_eq!(changed["contentHash"], prepared["contentHash"]);
}
