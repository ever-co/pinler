// SPDX-License-Identifier: Apache-2.0
//! The summary: the entries of a project counted by stage, and the product's own site before the first entry went out
//! and now, from the research of the installation.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait as _;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::check::{LIST_ID, PULL, Sent};
use super::{Server, Setup, built, the_profile};
use crate::tables::event;
use crate::tables::kinds::State as EntryState;

/// The research of the installation, with readings of the product's site for the first project of the first workspace.
pub(super) fn research(workspace: &Workspace) -> Arc<FakeResearchData> {
    let project = CountedIds::default().next();
    let run = Uuid::from_u128(7);
    let fixture = json!({
        "now": "2026-12-15T09:00:00Z",
        "projects": [{ "id": project, "workspace": workspace.id, "domain": "pg-bridge.example.com" }],
        "runs": [],
        "site_readings": {
            project.to_string(): [{
                "site": "pg-bridge.example.com",
                "referring_domains": { "value": 30, "read_at": "2026-12-12", "run": run },
            }],
        },
    });
    let fake = FakeResearchData::from_file(&fixture.to_string());
    Arc::new(fake.unwrap_or_else(|error| panic!("{error}")))
}

impl Server {
    /// The summary of the project.
    async fn summary(&self, workspace: &Workspace, project: ProjectId) -> (StatusCode, Value) {
        let caller = operator_of(workspace);
        let path = format!("/v1/projects/{}/submissions/summary", project.uuid());
        self.send(&caller, Method::GET, &path, None).await
    }

    /// An entry of the project for this destination, in this state.
    pub(super) async fn in_state(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        destination: &str,
        state: EntryState,
    ) -> Uuid {
        let sent = Sent {
            destination,
            state,
            change: json!({ "repository": "example-org/awesome-databases" }),
            receipt: ("pull-request", PULL, Some(12)),
        };
        let id = self.sent(workspace, project, sent).await;
        Uuid::parse_str(&id).unwrap_or_else(|error| panic!("{error}"))
    }

    /// An event of an entry, as a check or a person left it.
    pub(super) async fn happened(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        entry: Uuid,
        event: Happened,
    ) {
        let Happened {
            kind,
            state,
            at,
            link,
            indexable,
        } = event;
        let row = event::ActiveModel {
            id: Set(self.ids.next()),
            workspace_id: Set(workspace.id.uuid()),
            project_id: Set(project.uuid()),
            submission_id: Set(entry),
            kind: Set(kind.to_owned()),
            state: Set(state),
            from_state: Set(None),
            reason: Set(None),
            url: Set(None),
            link_read: Set(link.is_some()),
            link: Set(link.flatten()),
            indexable: Set(indexable),
            linked_lists: Set(None),
            detail: Set(json!({})),
            created_at: Set(at),
        };
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        event::Entity::insert(row)
            .exec_without_returning(txn.conn())
            .await
            .expect("an event");
        txn.commit().await.expect("committed");
    }

    /// The event of an entry that went out, at this moment.
    pub(super) async fn went_out(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        entry: Uuid,
        at: OffsetDateTime,
    ) {
        let sent = Happened::new("sent", EntryState::Sent, at);
        self.happened(workspace, project, entry, sent).await;
    }
}

/// An event a test stores.
pub(super) struct Happened {
    kind: &'static str,
    state: EntryState,
    at: OffsetDateTime,
    /// The link a check read, null for a page without one; none when no check read it.
    #[expect(clippy::option_option)]
    link: Option<Option<Value>>,
    indexable: Option<bool>,
}

impl Happened {
    pub(super) const fn new(kind: &'static str, state: EntryState, at: OffsetDateTime) -> Self {
        Self {
            kind,
            state,
            at,
            link: None,
            indexable: None,
        }
    }
}

#[tokio::test]
async fn the_summary_counts_the_stages_with_the_product_site() {
    let [acme, other] = two_workspaces();
    let research = research(&acme);
    let server = built(Setup {
        research_data: Some(Arc::clone(&research)),
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);

    let (status, empty) = server.summary(&acme, project).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    let latest = json!({
        "referringDomains": { "value": 30, "readAt": "2026-12-12", "runId": Uuid::from_u128(7) },
        "monthlyVisits": null,
    });
    assert_eq!(
        empty,
        json!({
            "prepared": 0, "sending": 0, "needsYou": 0, "sent": 0, "accepted": 0, "listed": 0, "closed": 0,
            "open": 0,
            "ownSite": {
                "site": "pg-bridge.example.com", "firstSentAt": null, "before": null, "latest": latest,
            },
        }),
        "without a profile the project domain is measured"
    );

    for state in [
        EntryState::Draft,
        EntryState::Approved,
        EntryState::NeedsYou,
        EntryState::Sent,
        EntryState::Listed,
        EntryState::Declined,
    ] {
        let destination = format!("directory:made-up-{}", state.word());
        server.in_state(&acme, project, &destination, state).await;
    }
    let first = server
        .in_state(&acme, project, LIST_ID, EntryState::Accepted)
        .await;
    let out_at = TEST_NOW - Duration::days(3);
    server.went_out(&acme, project, first, out_at).await;
    server
        .went_out(&acme, project, first, TEST_NOW - Duration::days(1))
        .await;

    // Every entry above saved the profile again, so the website changes last.
    let caller = operator_of(&acme);
    let profile = format!("/v1/projects/{}/profile", project.uuid());
    let mut saved = the_profile();
    saved["websiteUrl"] = json!("https://www.Elsewhere.example.com/start");
    server
        .send(&caller, Method::PUT, &profile, Some(saved))
        .await;
    let (_, counted) = server.summary(&acme, project).await;
    let stages = [
        "prepared", "sending", "needsYou", "sent", "accepted", "listed", "closed", "open",
    ];
    let numbers: Vec<&Value> = stages.iter().map(|stage| &counted[*stage]).collect();
    assert_eq!(
        numbers,
        [
            &json!(2),
            &json!(0),
            &json!(1),
            &json!(1),
            &json!(1),
            &json!(1),
            &json!(1),
            &json!(6)
        ]
    );
    let own = &counted["ownSite"];
    assert_eq!(
        own["site"], "elsewhere.example.com",
        "the website comes first"
    );
    assert_eq!(own["firstSentAt"], "2026-02-27T09:00:00.000Z");
    let unmeasured = json!({ "referringDomains": null, "monthlyVisits": null });
    assert_eq!(own["before"], unmeasured);
    assert_eq!(own["latest"], unmeasured);
    let asked = research.asked();
    let before = asked.iter().find(|line| line.contains("until"));
    assert!(
        before
            .is_some_and(|line| line.contains("2026-02-27T09:00:00Z")
                && line.contains("pg-bridge.example.com")),
        "the readings before are asked as they stood then, with the project's own site: {asked:?}"
    );

    let (status, _) = server.summary(&other, project).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace has no such project"
    );
}

#[tokio::test]
async fn the_report_has_a_line_per_entry_the_oldest_first() {
    let server = built(Setup::default()).await;
    let [acme, other] = two_workspaces();
    let project = server.project(&acme);
    let listed = server
        .in_state(&acme, project, LIST_ID, EntryState::Listed)
        .await;
    let draft = server
        .in_state(&acme, project, "directory:made-up", EntryState::Draft)
        .await;
    let prepared = Happened::new("prepared", EntryState::Draft, TEST_NOW);
    server.happened(&acme, project, listed, prepared).await;
    server
        .went_out(&acme, project, listed, TEST_NOW + Duration::minutes(2))
        .await;
    let mut checked = Happened::new(
        "checked",
        EntryState::Listed,
        TEST_NOW + Duration::minutes(30),
    );
    checked.link = Some(Some(
        json!({ "href": "https://pg-bridge.example.com", "rel": ["nofollow"] }),
    ));
    checked.indexable = Some(true);
    server.happened(&acme, project, listed, checked).await;
    let mut linked = Happened::new(
        "linked",
        EntryState::Listed,
        TEST_NOW + Duration::minutes(40),
    );
    linked.link = Some(None);
    server.happened(&acme, project, listed, linked).await;

    let caller = operator_of(&acme);
    let report = format!("/v1/projects/{}/submissions/report", project.uuid());
    let (status, lines) = server.send(&caller, Method::GET, &report, None).await;
    assert_eq!(status, StatusCode::OK, "{lines}");
    let lines = lines.as_array().cloned().unwrap_or_default();
    assert_eq!(lines.len(), 2);
    let first = &lines[0];
    assert_eq!(first["submissionId"], listed.to_string());
    assert_eq!(first["destinationId"], LIST_ID);
    assert!(first["destination"].is_string(), "the catalog names it");
    assert_eq!(first["state"], "listed");
    assert_eq!(first["address"], PULL);
    assert_eq!(first["preparedAt"], "2026-03-02T09:00:00.000Z");
    assert_eq!(first["sentAt"], "2026-03-02T09:02:00.000Z");
    assert_eq!(first["stateSince"], "2026-03-02T09:30:00.000Z");
    assert_eq!(
        first["link"],
        json!({ "found": false, "href": null, "rel": [], "followed": false }),
        "the last check found no link"
    );
    assert_eq!(first["indexable"], true);
    assert_eq!(lines[1]["submissionId"], draft.to_string());
    assert_eq!(lines[1]["link"], Value::Null);
    assert_eq!(lines[1]["sentAt"], Value::Null);

    let (_, second) = server
        .send(
            &caller,
            Method::GET,
            &format!("{report}?limit=1&offset=1"),
            None,
        )
        .await;
    assert_eq!(second.as_array().map(Vec::len), Some(1));
    assert_eq!(second[0]["submissionId"], draft.to_string());

    let (status, _) = server
        .send(&operator_of(&other), Method::GET, &report, None)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace has no such project"
    );
}
