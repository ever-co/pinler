// SPDX-License-Identifier: Apache-2.0
//! What an entry is held back for, and the sentence each refusal says: a directory that shows the product already, an
//! approval of something that cannot go out, content that changed after its approval, and what the demo does not do.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::http::{Method, StatusCode};
use ever_pinler_core::principal::{Principal, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::Module as _;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, ExprTrait as _, Query};
use sea_orm::{ColumnTrait as _, ConnectionTrait as _, EntityTrait as _, QueryFilter as _};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{HASH, Server, Setup, built, server, the_profile};
use crate::SubmissionsModule;
use crate::catalogue::DESTINATION_FILES;
use crate::http::{connection, prepare, suggest};
use crate::tables::kinds::State as EntryState;
use crate::tables::{entry, profile};

/// A directory with a public search, and one that takes nothing any more.
const SEARCHED: &str = "directory:search-example";
const CLOSED: &str = "directory:closed";
const SEARCH: &str = "https://directory.example.com/search?q=Pg%20Bridge";

fn playbooks() -> String {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/search");
    format!("{folder}/search-example.json,{folder}/closed.json")
}

/// The search page of the directory, which repeats the name it was asked for: nothing found, then out of order, then
/// the product with its own address, then a page of the directory about it.
fn search_pages() -> Recorded {
    let page = |found: &str| {
        let text = format!("<h1>Results for Pg Bridge</h1>{found}");
        json!({ "status": 200, "headers": { "content-type": "text/html" }, "text": text })
    };
    let own = page("<a href=\"https://pg-bridge.example.com\">Pg Bridge</a>");
    let listed = page("<a href=\"/tools/example-org/pg-bridge\">Pg Bridge</a>");
    let (address, _) = SEARCH.split_once('?').expect("a query");
    let request = json!({ "url": address, "query": { "q": "Pg Bridge" } });
    let exchanges = json!({ "exchanges": [
        { "name": "none", "request": request, "answer": page("<p>No results.</p>"), "times": 1 },
        { "name": "broken", "after": "none", "request": request, "answer": { "status": 503, "text": "" }, "times": 1 },
        { "name": "own", "after": "broken", "request": request, "answer": own, "times": 1 },
        { "name": "listed", "after": "own", "request": request, "answer": listed },
    ]});
    Recorded::from_files(&[&exchanges.to_string()])
}

impl Server {
    async fn post(&self, caller: &Principal, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(caller, Method::POST, path, Some(body)).await
    }

    /// What the newest event of the entry says the search showed.
    async fn searched(&self, caller: &Principal, path: &str) -> Value {
        let (_, read) = self.send(caller, Method::GET, path, None).await;
        read["events"][0]["detail"]["search"].clone()
    }

    /// Changes the row of an entry, as another process would.
    async fn write(&self, workspace: &Workspace, id: &str, values: entry::ActiveModel) {
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        let id = Uuid::parse_str(id).expect("an id");
        entry::Entity::update_many()
            .set(values)
            .filter(entry::Column::Id.eq(id))
            .exec(txn.conn())
            .await
            .expect("written");
        txn.commit().await.expect("committed");
    }

    /// Answers a request that reaches the entry and the profile of the project while another process changes both: the
    /// request waits for the other change to be stored.
    async fn sent_between(
        &self,
        workspace: &Workspace,
        id: &str,
        request: impl Future<Output = (StatusCode, Value)>,
    ) -> (StatusCode, Value) {
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        let id = Uuid::parse_str(id).expect("an id");
        entry::Entity::update_many()
            .col_expr(entry::Column::State, Expr::value(EntryState::Skipped))
            .filter(entry::Column::Id.eq(id))
            .exec(txn.conn())
            .await
            .expect("written");
        let next = Expr::col(profile::Column::Revision).add(1);
        profile::Entity::update_many()
            .col_expr(profile::Column::Revision, next)
            .exec(txn.conn())
            .await
            .expect("written");
        let stored = async {
            let waits = "EXISTS (SELECT 1 FROM pg_locks WHERE NOT granted AND transactionid = pg_current_xact_id()::xid)";
            let waits = Query::select().expr(Expr::cust(waits)).to_owned();
            loop {
                let row = txn.conn().query_one(&waits).await.expect("an answer");
                let row = row.expect("one row");
                if row.try_get_by_index(0).expect("a flag") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            txn.commit().await.expect("committed");
        };
        tokio::join!(request, stored).0
    }
}

fn refused((status, answer): &(StatusCode, Value)) -> (StatusCode, &str) {
    (*status, answer["message"].as_str().unwrap_or_default())
}

#[tokio::test]
async fn a_directory_search_that_already_shows_the_product_holds_the_entry_back() {
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let server = built(Setup {
        outbound: Some(Arc::new(search_pages())),
        settings: vec![(DESTINATION_FILES, playbooks())],
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let profile = format!("/v1/projects/{}/profile", project.uuid());
    let saved = server
        .send(&caller, Method::PUT, &profile, Some(the_profile()))
        .await;
    assert_eq!(saved.0, StatusCode::OK);
    let entries = format!("/v1/projects/{}/submissions", project.uuid());
    let (status, draft) = server
        .post(&caller, &entries, json!({ "destinationId": SEARCHED }))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{draft}");
    assert_eq!(
        draft["problems"],
        json!([]),
        "the name the page repeats is no match"
    );
    let entry = format!("{entries}/{}", draft["id"].as_str().expect("an id"));
    let (approve, refresh) = (format!("{entry}/approve"), format!("{entry}/refresh"));
    let content = json!({ "contentHash": draft["contentHash"] });
    let state = |state: &str| json!({ "url": SEARCH, "state": state });
    assert_eq!(server.searched(&caller, &entry).await, state("not-seen"));
    let (_, approved) = server.post(&caller, &approve, content.clone()).await;
    assert_eq!(approved["state"], "approved");

    let (_, unread) = server.post(&caller, &refresh, json!({})).await;
    assert_eq!(
        (&unread["state"], &unread["problems"]),
        (&json!("approved"), &json!([])),
        "a search that cannot be read keeps the approval"
    );
    assert_eq!(server.searched(&caller, &entry).await, state("unreadable"));

    let (_, seen) = server.post(&caller, &refresh, json!({})).await;
    assert_eq!(seen["state"], "draft");
    assert_eq!(seen["contentHash"], draft["contentHash"]);
    let duplicate = json!([{ "code": "duplicate", "message": "Search Example already shows this product in its search." }]);
    assert_eq!(seen["problems"], duplicate);
    assert_eq!(server.searched(&caller, &entry).await, state("seen"));
    let (status, _) = server.post(&caller, &approve, content).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (_, linked) = server.post(&caller, &refresh, json!({})).await;
    assert_eq!(
        linked["problems"], duplicate,
        "a result link of the directory counts too"
    );
}

#[tokio::test]
async fn an_entry_that_cannot_go_out_is_not_approved() {
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let server = built(Setup {
        settings: vec![(DESTINATION_FILES, playbooks())],
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let id = server.draft(&acme, project, json!([])).await;
    let entry = format!("/v1/projects/{}/submissions/{id}", project.uuid());
    let approve = format!("{entry}/approve");
    let content = json!({ "contentHash": HASH });

    let closed = entry::ActiveModel {
        destination_id: Set(CLOSED.to_owned()),
        ..Default::default()
    };
    server.write(&acme, &id, closed).await;
    let answer = server.post(&caller, &approve, content.clone()).await;
    assert_eq!(
        refused(&answer),
        (
            StatusCode::CONFLICT,
            "Closed Directory does not take submissions."
        )
    );

    // A form destination whose prepared entry holds no form leaves the agent without a step.
    let (_, read) = server.send(&caller, Method::GET, &entry, None).await;
    let mut change = read["change"].clone();
    change["form"] = Value::Null;
    let without_form = entry::ActiveModel {
        destination_id: Set("directory:example".to_owned()),
        change: Set(change),
        ..Default::default()
    };
    server.write(&acme, &id, without_form).await;
    let answer = server.post(&caller, &approve, content.clone()).await;
    assert_eq!(
        refused(&answer),
        (
            StatusCode::CONFLICT,
            "Pinler has no way to send an entry to Example Directory yet."
        )
    );

    let sent = entry::ActiveModel {
        state: Set(EntryState::Sent),
        ..Default::default()
    };
    server.write(&acme, &id, sent).await;
    let answer = server.post(&caller, &approve, content).await;
    assert_eq!(
        refused(&answer),
        (StatusCode::CONFLICT, "Only a draft can be approved.")
    );
}

#[tokio::test]
async fn an_entry_that_changed_after_its_approval_is_reviewed_again() {
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let server = server().await;
    let project = server.project(&acme);
    let id = server.draft(&acme, project, json!([])).await;
    let entry = format!("/v1/projects/{}/submissions/{id}", project.uuid());
    let (_, approved) = server
        .post(
            &caller,
            &format!("{entry}/approve"),
            json!({ "contentHash": HASH }),
        )
        .await;
    assert_eq!(approved["state"], "approved");
    let other = entry::ActiveModel {
        content_hash: Set("1".repeat(64)),
        ..Default::default()
    };
    server.write(&acme, &id, other).await;
    let again = "The entry changed since it was approved. Review it again.";
    let handoff = server
        .send(&caller, Method::GET, &format!("{entry}/handoff"), None)
        .await;
    assert_eq!(refused(&handoff), (StatusCode::CONFLICT, again));
    let address = json!({ "url": "https://directory.example.com/servers/pg-bridge" });
    let recorded = server
        .post(&caller, &format!("{entry}/result"), address)
        .await;
    assert_eq!(refused(&recorded), (StatusCode::CONFLICT, again));
}

#[tokio::test]
async fn a_change_that_came_in_between_is_not_written_over() {
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let server = server().await;
    let project = server.project(&acme);
    let id = server.draft(&acme, project, json!([])).await;
    let path = format!("/v1/projects/{}", project.uuid());

    let mut renamed = the_profile();
    renamed["name"] = json!("Pg Bridge Next");
    let profile = format!("{path}/profile");
    let request = server.send(&caller, Method::PUT, &profile, Some(renamed));
    let answer = server.sent_between(&acme, &id, request).await;
    let again = "The profile changed while it was saved. Save it again.";
    assert_eq!(refused(&answer), (StatusCode::CONFLICT, again));
    let (_, kept) = server.send(&caller, Method::GET, &profile, None).await;
    assert_eq!(kept["name"], "Pg Bridge");

    let draft = entry::ActiveModel {
        state: Set(EntryState::Draft),
        ..Default::default()
    };
    server.write(&acme, &id, draft).await;
    let entry = format!("{path}/submissions/{id}");
    let words = json!({ "entry": "Read-only queries for MCP clients." });
    let request = server.send(&caller, Method::PATCH, &entry, Some(words));
    let answer = server.sent_between(&acme, &id, request).await;
    let again = "The submission changed while it was being prepared. Read it again.";
    assert_eq!(refused(&answer), (StatusCode::CONFLICT, again));
    let (_, kept) = server.send(&caller, Method::GET, &entry, None).await;
    assert_eq!(
        (&kept["state"], &kept["entryOverride"]),
        (&json!("skipped"), &Value::Null)
    );
}

/// The guard of the server reads the sentence from the document of the module and says it before it asks who calls.
#[test]
fn the_demo_says_what_it_does_not_do() {
    let (_, document, _) = SubmissionsModule.router().into_parts();
    let document = serde_json::to_value(document).expect("a document");
    let mut sentences = BTreeMap::new();
    for (path, operations) in document["paths"].as_object().expect("paths") {
        for (method, operation) in operations.as_object().expect("operations") {
            let sentence = &operation["x-pinler-policy"]["access"]["demo_unavailable"];
            if let Some(sentence) = sentence.as_str() {
                sentences.insert(format!("{method} {path}"), sentence.to_owned());
            }
        }
    }
    let entry = "/v1/projects/{id}/submissions/{submissionId}";
    let expected = [
        (
            "delete /v1/github-connection".to_owned(),
            connection::NOT_IN_DEMO,
        ),
        (
            "put /v1/github-connection".to_owned(),
            connection::NOT_IN_DEMO,
        ),
        (
            "post /v1/projects/{id}/profile/facts".to_owned(),
            prepare::NOT_IN_DEMO,
        ),
        (
            "post /v1/projects/{id}/submissions".to_owned(),
            prepare::NOT_IN_DEMO,
        ),
        (format!("patch {entry}"), prepare::NOT_IN_DEMO),
        (format!("post {entry}/check"), prepare::NOT_IN_DEMO),
        (format!("post {entry}/refresh"), prepare::NOT_IN_DEMO),
        (format!("post {entry}/send"), prepare::NOT_IN_DEMO),
        (
            format!("post {entry}/summary-suggestion"),
            suggest::NOT_IN_DEMO,
        ),
    ];
    let expected = expected.map(|(operation, sentence)| (operation, sentence.to_owned()));
    assert_eq!(sentences, BTreeMap::from(expected));
}
