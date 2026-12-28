// SPDX-License-Identifier: Apache-2.0
//! Checking where a sent entry stands: a pull request on the made-up host, a listing page and the registry from
//! recorded answers.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destinations::methods::REGISTRY_URL;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::testing::FakeResearch;
use ever_pinler_source_control_api::{Thread, ThreadComment};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait;
use serde_json::{Value, json};

use super::{Server, Setup, built, the_profile};
use crate::tables::entry;
use crate::tables::kinds::State as EntryState;

/// The made-up list on GitHub, and its pull request.
pub(super) const LIST_ID: &str = "github:example-org/awesome-databases";
pub(super) const PULL: &str = "https://github.com/example-org/awesome-databases/pull/12";
/// The listing page on the made-up directory.
const PAGE: &str = "https://directory.example.com/servers/pg-bridge";
/// The made-up registry.
const REGISTRY: &str = "https://registry.example.test";
const SERVER_PATH: &str = "/v0.1/servers/io.github.example-org%2Fpg-bridge/versions/latest";

/// How a sent entry was recorded.
pub(super) struct Sent<'a> {
    pub(super) destination: &'a str,
    pub(super) state: EntryState,
    pub(super) change: Value,
    pub(super) receipt: (&'a str, &'a str, Option<i64>),
}

impl Server {
    /// A sent entry of the project, as recording its address leaves it, after its profile.
    pub(super) async fn sent(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        sent: Sent<'_>,
    ) -> String {
        let caller = operator_of(workspace);
        let profile = format!("/v1/projects/{}/profile", project.uuid());
        let (status, saved) = self
            .send(&caller, Method::PUT, &profile, Some(the_profile()))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let id = self.ids.next();
        let (kind, url, number) = sent.receipt;
        let row = entry::ActiveModel {
            id: Set(id),
            workspace_id: Set(workspace.id.uuid()),
            project_id: Set(project.uuid()),
            destination_id: Set(sent.destination.to_owned()),
            destination_revision: Set(2),
            profile_revision: Set(1),
            state: Set(sent.state),
            route: Set(None),
            section: Set(None),
            entry_override: Set(None),
            description_override: Set(None),
            plan: Set(None),
            change: Set(sent.change),
            content_hash: Set("0".repeat(64)),
            problems: Set(json!([])),
            sections: Set(Vec::new()),
            request_key: Set(None),
            approved_hash: Set(Some("0".repeat(64))),
            approved_at: Set(Some(TEST_NOW)),
            receipt_kind: Set(Some(kind.to_owned())),
            receipt_url: Set(Some(url.to_owned())),
            receipt_number: Set(number),
            error: Set(None),
            last_checked_at: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        entry::Entity::insert(row)
            .exec_without_returning(txn.conn())
            .await
            .expect("an entry");
        txn.commit().await.expect("committed");
        id.to_string()
    }

    /// Checks the entry and gives the status and the answer.
    pub(super) async fn check(&self, workspace: &Workspace, path: &str) -> (StatusCode, Value) {
        let caller = operator_of(workspace);
        let check = format!("{path}/check");
        self.send(&caller, Method::POST, &check, None).await
    }

    /// The kinds of the events of the entry, newest first, with the detail of the newest.
    async fn events(&self, workspace: &Workspace, path: &str) -> (Vec<String>, Value) {
        let caller = operator_of(workspace);
        let (_, read) = self.send(&caller, Method::GET, path, None).await;
        let events = read["events"].as_array().cloned().unwrap_or_default();
        let kinds = events.iter().filter_map(|event| event["kind"].as_str());
        let kinds = kinds.map(str::to_owned).collect();
        (
            kinds,
            events
                .first()
                .map_or(Value::Null, |event| event["detail"].clone()),
        )
    }
}

pub(super) fn thread(open: bool, merged: bool, comments: Vec<ThreadComment>) -> Thread {
    Thread {
        url: PULL.to_owned(),
        open,
        merged,
        state_reason: None,
        author: "maker".to_owned(),
        reviews: Vec::new(),
        comments,
    }
}

fn comment(login: &str, at: &str, number: u32) -> ThreadComment {
    ThreadComment {
        login: login.to_owned(),
        bot: false,
        created_at: at.to_owned(),
        url: format!("{PULL}#issuecomment-{number}"),
    }
}

fn sentence(answer: &Value) -> Option<&str> {
    answer["message"].as_str()
}

#[tokio::test]
async fn a_pull_request_is_followed_until_it_is_merged() {
    let server = built(Setup::default()).await;
    let [acme, _] = two_workspaces();
    let project = server.project(&acme);
    let change = json!({ "repository": "example-org/awesome-databases", "file": "README.md" });
    let sent = Sent {
        destination: LIST_ID,
        state: EntryState::Sent,
        change,
        receipt: ("pull-request", PULL, Some(12)),
    };
    let id = server.sent(&acme, project, sent).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());

    server
        .source
        .show_thread(Some(thread(true, false, Vec::new())));
    let (status, waiting) = server.check(&acme, &path).await;
    assert_eq!(status, StatusCode::OK, "{waiting}");
    assert_eq!(waiting["state"], "sent");
    assert_ne!(waiting["lastCheckedAt"], Value::Null);
    assert_eq!(server.events(&acme, &path).await.0, Vec::<String>::new());

    let asked = vec![comment("keeper", "2026-12-13T10:00:00Z", 5)];
    server
        .source
        .show_thread(Some(thread(true, false, asked.clone())));
    let (_, needs_you) = server.check(&acme, &path).await;
    assert_eq!(needs_you["state"], "needs_you");
    let (kinds, detail) = server.events(&acme, &path).await;
    assert_eq!(kinds, ["checked"]);
    let link = format!("{PULL}#issuecomment-5");
    assert_eq!(
        detail,
        json!({ "from": "sent", "reason": "comment", "url": link })
    );
    let (_, again) = server.check(&acme, &path).await;
    assert_eq!(again["state"], "needs_you");
    assert_eq!(
        server.events(&acme, &path).await.0.len(),
        1,
        "the same question is no news"
    );
    let mut more = asked;
    more.push(comment("keeper", "2026-12-14T10:00:00Z", 6));
    server.source.show_thread(Some(thread(true, false, more)));
    server.check(&acme, &path).await;
    let (kinds, detail) = server.events(&acme, &path).await;
    assert_eq!(kinds.len(), 2, "a new question moves the link");
    assert_eq!(detail["url"], format!("{PULL}#issuecomment-6"));

    server
        .source
        .show_thread(Some(thread(false, true, Vec::new())));
    let (_, merged) = server.check(&acme, &path).await;
    assert_eq!(merged["state"], "accepted");
    let (_, detail) = server.events(&acme, &path).await;
    assert_eq!(
        detail,
        json!({ "from": "needs_you", "reason": "merged", "url": PULL })
    );
    let (status, refused) = server.check(&acme, &path).await;
    assert_eq!(
        (status, sentence(&refused)),
        (
            StatusCode::CONFLICT,
            Some("Only a sent entry can be checked.")
        )
    );
}

#[tokio::test]
async fn a_thread_that_is_gone_or_unknown_is_noted_or_refused() {
    let server = built(Setup::default()).await;
    let [acme, _] = two_workspaces();
    let project = server.project(&acme);
    let change = json!({ "repository": "example-org/awesome-databases" });
    let gone = Sent {
        destination: LIST_ID,
        state: EntryState::Sent,
        change: change.clone(),
        receipt: ("pull-request", PULL, Some(12)),
    };
    let id = server.sent(&acme, project, gone).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());
    let (_, noted) = server.check(&acme, &path).await;
    assert_eq!(noted["state"], "sent");
    assert_eq!(
        noted["error"],
        format!("GitHub has no pull request at {PULL}.")
    );
    server.source.set_reachable(false);
    let (status, failed) = server.check(&acme, &path).await;
    assert_eq!(
        (status, sentence(&failed)),
        (
            StatusCode::BAD_GATEWAY,
            Some("GitHub could not be reached.")
        )
    );

    let form = Sent {
        destination: "directory:example",
        state: EntryState::Sent,
        change,
        receipt: ("form", "https://directory.example.com/thanks", None),
    };
    let id = server.sent(&acme, project, form).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());
    let (status, refused) = server.check(&acme, &path).await;
    let followed = "Pinler follows pull requests, issues and listing pages. Record the listing page once the destination shows it.";
    assert_eq!(
        (status, sentence(&refused)),
        (StatusCode::CONFLICT, Some(followed))
    );
}

/// The listing page as the directory shows it, in three steps: listed with a nofollow link, the same page without
/// it, then gone.
fn directory() -> Recorded {
    let page = |rel: &str| {
        format!(
            "<html><body><h1>Pg Bridge</h1><a href=\"https://github.com/example-org/pg-bridge\"{rel}>Source</a></body></html>"
        )
    };
    let html = json!({ "content-type": "text/html" });
    let exchanges = json!({ "exchanges": [
        {
            "name": "listed",
            "request": { "url": PAGE },
            "answer": { "status": 200, "headers": html, "text": page(" rel=\"nofollow\"") },
            "times": 2,
        },
        {
            "name": "followed",
            "after": "listed",
            "request": { "url": PAGE },
            "answer": { "status": 200, "headers": html, "text": page("") },
            "times": 1,
        },
        {
            "name": "gone",
            "after": "followed",
            "request": { "url": PAGE },
            "answer": { "status": 404, "text": "Not found" },
        },
    ]});
    Recorded::from_files(&[&exchanges.to_string()])
}

/// The research of the installation, which knows the first project the server makes in the first workspace.
pub(super) fn research(workspace: &Workspace) -> Arc<FakeResearch> {
    let project = CountedIds::default().next();
    let fixture = json!({
        "now": "2026-12-15T09:00:00Z",
        "projects": [{ "id": project, "workspace": workspace.id }],
    });
    let fake = FakeResearch::from_file(&fixture.to_string());
    Arc::new(fake.unwrap_or_else(|error| panic!("{error}")))
}

#[tokio::test]
async fn a_listing_page_is_followed_with_its_link_until_it_goes_away() {
    let [acme, _] = two_workspaces();
    let research = research(&acme);
    let setup = Setup {
        outbound: Some(Arc::new(directory())),
        research: Some(research.clone()),
        ..Setup::default()
    };
    let server = built(setup).await;
    let project = server.project(&acme);
    let sent = Sent {
        destination: "directory:example",
        state: EntryState::Sent,
        change: json!({ "form": { "url": "https://directory.example.com/submit" } }),
        receipt: ("listing", PAGE, None),
    };
    let id = server.sent(&acme, project, sent).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());

    let (status, listed) = server.check(&acme, &path).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["state"], "listed");
    let link = json!({ "href": "https://github.com/example-org/pg-bridge", "rel": ["nofollow"] });
    let (_, detail) = server.events(&acme, &path).await;
    assert_eq!(
        detail,
        json!({ "from": "sent", "reason": "shown", "url": PAGE, "link": link, "indexable": true })
    );
    server.check(&acme, &path).await;
    assert_eq!(
        server.events(&acme, &path).await.0.len(),
        1,
        "the same reading is no news"
    );

    let (_, followed) = server.check(&acme, &path).await;
    assert_eq!(followed["state"], "listed");
    let (kinds, detail) = server.events(&acme, &path).await;
    assert_eq!(kinds, ["linked", "checked"]);
    let link = json!({ "href": "https://github.com/example-org/pg-bridge", "rel": [] });
    assert_eq!(
        detail,
        json!({ "url": PAGE, "link": link, "indexable": true })
    );

    let (_, removed) = server.check(&acme, &path).await;
    assert_eq!(removed["state"], "removed");
    let (_, detail) = server.events(&acme, &path).await;
    assert_eq!(
        detail,
        json!({ "from": "listed", "reason": "missing", "url": PAGE })
    );
    let records = research.asked();
    assert_eq!(records.len(), 1, "{records:?}");
    let record = records.first().cloned().unwrap_or_default();
    assert!(record.starts_with("record "), "{record}");
    assert!(
        record.contains("\"capability\":\"listing-check\""),
        "{record}"
    );
    assert!(
        record.contains(&format!("\"series_key\":\"listing:{id}\"")),
        "{record}"
    );
}

#[tokio::test]
async fn a_published_server_is_followed_on_the_registry() {
    let answer = |status: &str| {
        let meta = json!({ "io.modelcontextprotocol.registry/official": { "status": status } });
        json!({ "status": 200, "json": { "server": { "name": "io.github.example-org/pg-bridge" }, "_meta": meta } })
    };
    let exchanges = json!({ "exchanges": [
        { "name": "unknown", "request": { "url": SERVER_PATH }, "answer": { "status": 404, "json": {} }, "times": 1 },
        { "name": "active", "after": "unknown", "request": { "url": SERVER_PATH }, "answer": answer("active"), "times": 1 },
        { "name": "deleted", "after": "active", "request": { "url": SERVER_PATH }, "answer": answer("deleted") },
    ]});
    let registry = Recorded::from_files(&[&exchanges.to_string()]);
    let setup = Setup {
        outbound: Some(Arc::new(registry)),
        settings: vec![(REGISTRY_URL, REGISTRY.to_owned())],
        ..Setup::default()
    };
    let server = built(setup).await;
    let [acme, _] = two_workspaces();
    let project = server.project(&acme);
    let official = format!("https://registry.modelcontextprotocol.io{SERVER_PATH}");
    let sent = Sent {
        destination: "directory:example",
        state: EntryState::Sent,
        change: json!({ "registry": { "name": "io.github.example-org/pg-bridge" } }),
        receipt: ("listing", &official, None),
    };
    let id = server.sent(&acme, project, sent).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());

    let (_, waiting) = server.check(&acme, &path).await;
    assert_eq!(waiting["state"], "sent");
    let not_yet = "The registry does not list io.github.example-org/pg-bridge yet.";
    assert_eq!(waiting["error"], not_yet);
    let (_, listed) = server.check(&acme, &path).await;
    assert_eq!(
        (listed["state"].clone(), listed["error"].clone()),
        (json!("listed"), Value::Null)
    );
    let (_, removed) = server.check(&acme, &path).await;
    assert_eq!(
        removed["state"], "removed",
        "a removal without research is still recorded"
    );
    let (kinds, detail) = server.events(&acme, &path).await;
    assert_eq!(kinds, ["checked", "checked"]);
    assert_eq!(
        detail,
        json!({ "from": "listed", "reason": "deleted", "url": official })
    );
}
