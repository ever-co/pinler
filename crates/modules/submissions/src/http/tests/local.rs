// SPDX-License-Identifier: Apache-2.0
//! The business on local directories: its details as the person keeps them, the listings the person added, each read to
//! see whether it shows the same name, address and phone number, and the local directories with no listing yet.

use std::sync::Arc;

use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::links::person_of;
use super::{Server, Setup, built};
use crate::catalogue::DESTINATION_FILES;

const MAPS: &str = "https://local-maps.example.com/biz/harbor-cafe";
const GUIDE: &str = "https://city-guide.test/places/harbor-cafe";
const WALLED: &str = "https://walled.example.com/harbor-cafe";

/// Two made-up local directories, read as the catalog would hand them over.
fn local_directories() -> String {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/local");
    ["local-maps", "town-pages"]
        .map(|name| format!("{folder}/{name}.json"))
        .join(",")
}

/// The listing pages as their sites answer them: one shows the business as kept, one another phone number, one refuses.
fn pages() -> Recorded {
    let same = "<h1>Harbor Cafe &amp; Bakery</h1><p>12 Quay St.<br>Example Bay, EX1 2AB</p>\
        <a href=\"tel:+442079460123\">020 7946 0123</a>";
    let other_phone = "<h1>Harbor Cafe & Bakery</h1><p>12 Quay Street, Example Bay EX1 2AB</p><p>020 7946 0999</p>";
    let page = |name: &str, url: &str, status: u16, text: &str| {
        json!({
            "name": name,
            "request": { "url": url },
            "answer": { "status": status, "headers": { "content-type": "text/html" }, "text": text },
        })
    };
    let exchanges = json!({ "exchanges": [
        page("maps", MAPS, 200, same),
        page("guide", GUIDE, 200, other_phone),
        page("walled", WALLED, 403, "Checking your browser"),
    ]});
    Recorded::from_files(&[&exchanges.to_string()]).refuse_unfitted()
}

fn business() -> Value {
    json!({
        "name": " Harbor Cafe & Bakery ",
        "street": "12 Quay Street",
        "city": "Example Bay",
        "postalCode": "EX1 2AB",
        "country": "",
        "phone": "+44 20 7946 0123",
    })
}

struct Local<'a> {
    server: &'a Server,
    workspace: &'a Workspace,
    project: ProjectId,
}

impl Local<'_> {
    async fn call(&self, method: Method, rest: &str, body: Option<Value>) -> (StatusCode, Value) {
        let caller = operator_of(self.workspace);
        let path = format!("/v1/projects/{}/local-listings{rest}", self.project.uuid());
        self.server.send(&caller, method, &path, body).await
    }

    async fn ok(&self, method: Method, rest: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.call(method, rest, body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    async fn add(&self, url: &str) -> Value {
        self.ok(Method::POST, "", Some(json!({ "url": url }))).await
    }
}

/// Each listing as `site:state:name,address,phone`, the seen parts as y or n.
fn states(view: &Value) -> Vec<String> {
    let listings = view["listings"].as_array().cloned().unwrap_or_default();
    let mark = |value: &Value| match value.as_bool() {
        Some(true) => "y",
        Some(false) => "n",
        None => "-",
    };
    let each = listings.iter().map(|listing| {
        let site = listing["site"].as_str().unwrap_or_default();
        let state = listing["state"].as_str().unwrap_or_default();
        let seen = [
            &listing["nameSeen"],
            &listing["addressSeen"],
            &listing["phoneSeen"],
        ]
        .map(mark);
        format!("{site}:{state}:{}", seen.join(","))
    });
    each.collect()
}

fn to_add(view: &Value) -> Vec<&str> {
    let open = view["toAdd"].as_array();
    open.map_or_else(Vec::new, |all| {
        let ids = all.iter().filter_map(|one| one["destinationId"].as_str());
        ids.collect()
    })
}

#[tokio::test]
async fn each_listing_is_read_against_the_business_as_the_person_keeps_it() {
    let [acme, _] = two_workspaces();
    let server = built(Setup {
        settings: vec![(DESTINATION_FILES, local_directories())],
        outbound: Some(Arc::new(pages())),
        ..Setup::default()
    })
    .await;
    let local = Local {
        server: &server,
        workspace: &acme,
        project: server.project(&acme),
    };
    let empty = local.ok(Method::GET, "", None).await;
    assert_eq!(empty["business"], Value::Null);
    assert_eq!(
        to_add(&empty),
        ["directory:local-maps", "directory:town-pages"]
    );
    let (status, refused) = local
        .call(Method::POST, "", Some(json!({ "url": MAPS })))
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a listing is read against saved details"
    );
    assert_eq!(
        refused["message"],
        "Save the name, address and phone number of the business first."
    );

    let saved = local.ok(Method::PUT, "/business", Some(business())).await;
    assert_eq!(
        saved["business"]["name"], "Harbor Cafe & Bakery",
        "kept without the spaces around it"
    );
    assert_eq!(
        saved["business"]["country"],
        Value::Null,
        "an empty part is not kept"
    );
    local.add(MAPS).await;
    local.add(GUIDE).await;
    let added = local.add(WALLED).await;
    let read = [
        "city-guide.test:differs:y,y,n",
        "local-maps.example.com:matches:y,y,y",
        "walled.example.com:unreadable:-,-,-",
    ];
    assert_eq!(states(&added), read, "{added}");
    assert_eq!(
        to_add(&added),
        ["directory:town-pages"],
        "a directory with a listing is not offered again"
    );
    let (status, twice) = local
        .call(
            Method::POST,
            "",
            Some(json!({ "url": format!("{MAPS}-2") })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "one listing a site: {twice}");
    let (status, _) = local
        .call(
            Method::POST,
            "",
            Some(json!({ "url": "http://local-maps.example.com/x" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "only https pages are read");

    let changed = local.ok(Method::PUT, "/business", Some(business())).await;
    let waiting = states(&changed)
        .iter()
        .filter(|line| line.contains(":unchecked:"))
        .count();
    assert_eq!(waiting, 3, "new details wait for the next check");
    let checked = local.ok(Method::POST, "/check", None).await;
    assert_eq!(states(&checked), read);

    let guide = checked["listings"][0]["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let removed = local.ok(Method::DELETE, &format!("/{guide}"), None).await;
    assert_eq!(states(&removed).len(), 2);
    let (status, _) = local.call(Method::DELETE, &format!("/{guide}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_a_person_who_changes_the_project_adds_a_listing_and_only_in_the_workspace() {
    let [acme, birch] = two_workspaces();
    let server = built(Setup {
        outbound: Some(Arc::new(pages())),
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let path = format!("/v1/projects/{}/local-listings", project.uuid());
    let (status, _) = server
        .send(&operator_of(&birch), Method::GET, &path, None)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace reads nothing"
    );
    let viewer = person_of(&acme, Role::Viewer);
    let request = Request::builder()
        .method(Method::PUT)
        .uri(format!("{path}/business"));
    let (status, _) = server
        .send_built(&viewer, request, Some(business()), true)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a viewer keeps no details");
    let (status, read) = server
        .send(&person_of(&acme, Role::Viewer), Method::GET, &path, None)
        .await;
    assert_eq!(status, StatusCode::OK, "a viewer reads them: {read}");
}
