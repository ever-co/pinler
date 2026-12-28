// SPDX-License-Identifier: Apache-2.0
//! The data of a workspace goes with it: every table is exported, moved and erased, and nothing of another goes along.

use std::collections::BTreeMap;

use axum::http::Method;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::{IdGenerator as _, WorkspaceId};
use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::{ExportSink, Module as _, PlanError};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait as _;
use serde_json::{Value, json};
use uuid::Uuid;

use super::check::LIST_ID;
use super::press::Press;
use super::{Server, server};
use crate::SubmissionsModule;
use crate::tables::kinds::{FoundKind, ListingCheck, PickupState, State, TargetState};
use crate::tables::{declared, event, found, local_listing, look, pickup, target};

/// The rows of an export, by table.
#[derive(Debug, Default, PartialEq)]
struct Rows(BTreeMap<String, Vec<Value>>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.entry(table.to_string()).or_default().push(row);
        Ok(())
    }
}

impl Server {
    async fn made(&self, workspace: &Workspace, method: Method, path: &str, body: Value) -> Value {
        let caller = operator_of(workspace);
        let (status, answer) = self.send(&caller, method, path, Some(body)).await;
        assert!(status.is_success(), "{path}: {status} {answer}");
        answer
    }

    /// Makes a project with a row in every table and answers the token of its report link.
    async fn filled(&self, workspace: &Workspace) -> String {
        let project = self.project(workspace);
        self.save_profile(workspace, project).await;
        let entry = self
            .in_state(workspace, project, LIST_ID, State::Listed)
            .await;
        let press = Press {
            server: self,
            workspace,
            project,
        };
        let release = press.approved().await;
        let release = release["id"].as_str().map(Uuid::parse_str);
        let release = release.expect("a release").expect("its id");
        let base = format!("/v1/projects/{}", project.uuid());
        let campaign = json!({ "paceCount": 2, "pacePer": "day" });
        let path = format!("{base}/submission-campaign");
        self.made(workspace, Method::PUT, &path, campaign).await;
        let business = json!({
            "name": "Harbor Cafe", "street": "12 Quay Street", "city": "Example Bay", "phone": "+44 20 7946 0123"
        });
        let path = format!("{base}/local-listings/business");
        self.made(workspace, Method::PUT, &path, business).await;
        let site = json!({ "url": "https://launch-pad.example.com" });
        let path = "/v1/destination-proposals";
        self.made(workspace, Method::POST, path, site).await;
        let path = format!("{base}/submissions/report/share");
        let shared = self.made(workspace, Method::POST, &path, json!({})).await;
        self.read_elsewhere(workspace, project, [entry, release])
            .await;
        let token = shared["token"].as_str().expect("a token");
        token.to_owned()
    }

    /// The rows that jobs and reads of other sites leave.
    async fn read_elsewhere(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        [entry, release]: [Uuid; 2],
    ) {
        let (of_workspace, of_project) = (workspace.id.uuid(), project.uuid());
        let app = self.database.app().await;
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        let happened = event::ActiveModel {
            id: Set(self.ids.next()),
            workspace_id: Set(of_workspace),
            project_id: Set(of_project),
            submission_id: Set(entry),
            kind: Set("listed".to_owned()),
            state: Set(State::Listed),
            link_read: Set(false),
            detail: Set(json!({})),
            created_at: Set(TEST_NOW),
            ..Default::default()
        };
        let aimed = target::ActiveModel {
            id: Set(self.ids.next()),
            workspace_id: Set(of_workspace),
            project_id: Set(of_project),
            destination_id: Set("directory:elsewhere".to_owned()),
            state: Set(TargetState::Proposed),
            position: Set(90),
            decided_at: Set(None),
            created_at: Set(TEST_NOW),
        };
        let seen = found::ActiveModel {
            id: Set(self.ids.next()),
            workspace_id: Set(of_workspace),
            project_id: Set(of_project),
            kind: Set(FoundKind::Site),
            key: Set("reviews.example.com".to_owned()),
            url: Set("https://reviews.example.com".to_owned()),
            mentions: Set(3),
            first_seen_at: Set(TEST_NOW),
            last_seen_at: Set(TEST_NOW),
        };
        let looked = look::ActiveModel {
            project_id: Set(of_project),
            workspace_id: Set(of_workspace),
            first_looked_at: Set(TEST_NOW),
            looked_at: Set(TEST_NOW),
            next_at: Set(TEST_NOW),
        };
        let listing = local_listing::ActiveModel {
            id: Set(self.ids.next()),
            workspace_id: Set(of_workspace),
            project_id: Set(of_project),
            site: Set("local-maps.example.com".to_owned()),
            url: Set("https://local-maps.example.com/biz/harbor-cafe".to_owned()),
            state: Set(ListingCheck::Unchecked),
            added_at: Set(TEST_NOW),
            ..Default::default()
        };
        let live = pickup::ActiveModel {
            id: Set(self.ids.next()),
            workspace_id: Set(of_workspace),
            project_id: Set(of_project),
            release_id: Set(release),
            site: Set("news.example.com".to_owned()),
            url: Set("https://news.example.com/pg-bridge".to_owned()),
            state: Set(PickupState::Live),
            checked_at: Set(TEST_NOW),
            added_at: Set(TEST_NOW),
            ..Default::default()
        };
        let conn = txn.conn();
        event::Entity::insert(happened)
            .exec(conn)
            .await
            .expect("an event");
        target::Entity::insert(aimed)
            .exec(conn)
            .await
            .expect("a target");
        found::Entity::insert(seen)
            .exec(conn)
            .await
            .expect("a site");
        look::Entity::insert(looked)
            .exec(conn)
            .await
            .expect("a look");
        local_listing::Entity::insert(listing)
            .exec(conn)
            .await
            .expect("a listing");
        pickup::Entity::insert(live)
            .exec(conn)
            .await
            .expect("a page");
        txn.commit().await.expect("kept");
    }

    /// What an export of the workspace holds.
    async fn exported(&self, workspace: WorkspaceId) -> Rows {
        let plan = SubmissionsModule.data_plan().expect("a plan");
        let cx = self.host.context(&SubmissionsModule);
        let txn = self.database.owner().await.txn().await;
        let mut rows = Rows::default();
        plan.export(&cx, &txn.expect("a transaction"), workspace, &mut rows)
            .await
            .expect("every table is read");
        rows
    }

    /// Whether the link opens a report.
    async fn opens(&self, workspace: &Workspace, token: &str) -> bool {
        self.open_link(workspace, token).await.is_ok()
    }
}

/// The rows without the workspace they belong to, which a move changes.
fn kept(mut rows: Rows) -> Rows {
    for row in rows.0.values_mut().flatten() {
        if let Some(row) = row.as_object_mut() {
            row.remove("workspace_id");
        }
    }
    rows
}

#[tokio::test]
async fn every_table_is_exported_moved_and_erased_with_its_workspace() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let token = server.filled(&acme).await;

    let rows = server.exported(acme.id).await;
    let tables: Vec<&String> = rows.0.keys().collect();
    let mut every: Vec<String> = declared().iter().map(|one| one.name.to_string()).collect();
    every.sort_unstable();
    assert_eq!(tables, every.iter().collect::<Vec<_>>());
    assert_eq!(rows.0["submissions_businesses"][0]["name"], "Harbor Cafe");
    assert_eq!(server.exported(birch.id).await, Rows::default());
    assert!(server.opens(&acme, &token).await);

    let plan = SubmissionsModule.data_plan().expect("a plan");
    let cx = server.host.context(&SubmissionsModule);
    let owner = server.database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    plan.relocate(&cx, &txn, acme.id, birch.id)
        .await
        .expect("moved");
    txn.commit().await.expect("kept");
    assert_eq!(server.exported(acme.id).await, Rows::default());
    assert_eq!(kept(server.exported(birch.id).await), kept(rows));

    let txn = owner.txn().await.expect("a transaction");
    plan.erase(&cx, &txn, birch.id).await.expect("erased");
    txn.commit().await.expect("kept");
    assert_eq!(server.exported(birch.id).await, Rows::default());
    assert!(!server.opens(&birch, &token).await, "the old link is dead");
}
