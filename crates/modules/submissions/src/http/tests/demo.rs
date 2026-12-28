// SPDX-License-Identifier: Apache-2.0
//! The founder of the demo finds the entries the old demo showed: the same destinations, states, words and days. The
//! old answer is in `tests/golden/api/demo.jsonl`, and the playbooks of that day in `packages/destinations/catalog`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use axum::http::{Method, StatusCode};
use ever_pinler_auth::settings::DEMO_ROLES;
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_jobs::JobHandler as _;
use ever_pinler_module_api::Module as _;
use ever_pinler_projects_api::{Project, ProjectId};
use ever_pinler_test_utils::{TEST_NOW, operator_of};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::{Server, Setup, built};
use crate::SubmissionsModule;
use crate::catalogue::DESTINATION_FILES;
use crate::demo::FillDemo;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
/// What an entry keeps from the preparing and the approval, word for word as before.
const KEPT: [&str; 13] = [
    "destinationId",
    "destinationRevision",
    "profileRevision",
    "state",
    "route",
    "section",
    "entryOverride",
    "change",
    "contentHash",
    "problems",
    "approvedHash",
    "receipt",
    "lastCheckedAt",
];

/// Every playbook of the old catalogue, as the setting takes files.
fn old_playbooks() -> String {
    let mut files = Vec::new();
    let mut folders = vec![Path::new(ROOT).join("packages/destinations/catalog")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).expect("the old catalogue") {
            let path = entry.expect("a file").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|kind| kind == "json") {
                files.push(path.display().to_string());
            }
        }
    }
    files.sort();
    files.join(",")
}

/// The entries the old demo answered with, by their destination.
fn recorded() -> BTreeMap<String, Value> {
    let path = Path::new(ROOT).join("tests/golden/api/demo.jsonl");
    let text = fs::read_to_string(path).expect("the recording");
    let steps = text
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("JSON"));
    let of_founder = steps
        .filter(|step| step["test"] == "each role opens a workspace seeded with invented research")
        .find(|step| {
            let path = step["request"]["path"].as_str().unwrap_or_default();
            path.ends_with("/submissions")
        });
    let step = of_founder.expect("the submissions of the founder");
    by_destination(&step["answer"]["body"]["json"])
}

fn by_destination(entries: &Value) -> BTreeMap<String, Value> {
    let entries = entries.as_array().expect("a list").iter();
    let named = entries.map(|entry| {
        let destination = entry["destinationId"].as_str().expect("a destination");
        (destination.to_owned(), entry.clone())
    });
    named.collect()
}

fn days_ago(moment: &Value) -> Option<i64> {
    let at = OffsetDateTime::parse(moment.as_str()?, &Rfc3339).expect("a moment");
    Some((TEST_NOW - at).whole_days())
}

async fn demo_server() -> Server {
    built(Setup {
        settings: vec![(DESTINATION_FILES, old_playbooks())],
        ..Setup::default()
    })
    .await
}

impl Server {
    /// The workspace of a role, with the project the demo gives the founder.
    async fn role(&self, name: &WorkspaceName, kind: WorkspaceKind) -> (Workspace, ProjectId) {
        let cx = self.host.context(&SubmissionsModule);
        let workspace = cx.workspaces().ensure(name, kind).await;
        let workspace = workspace.expect("a workspace");
        let id = ProjectId::from(self.ids.next());
        self.projects.add(Project {
            id,
            workspace_id: workspace.id,
            name: "Tidepool".to_owned(),
            domain: "tidepool.example".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        });
        (workspace, id)
    }

    /// Fills the workspace as the host does, and keeps it.
    async fn fill(&self, workspace: &Workspace) {
        let plan = SubmissionsModule.data_plan().expect("a plan");
        let cx = self.host.context(&SubmissionsModule);
        let owner = self.database.owner().await;
        let txn = owner.txn().await.expect("a transaction");
        plan.demo(&cx, &txn, workspace).await.expect("filled");
        txn.commit().await.expect("kept");
    }

    /// Runs every queued fill, as the worker would.
    async fn run_fills(&self) -> usize {
        let cx = self.host.context(&SubmissionsModule);
        let jobs = self.host.jobs();
        for job in &jobs {
            assert_eq!((job.kind.as_str(), job.workspace), ("fill-demo", None));
            FillDemo.run(&cx, job).await.expect("the fill ran");
        }
        jobs.len()
    }

    async fn answer_of(&self, workspace: &Workspace, path: String) -> Value {
        let caller = operator_of(workspace);
        let (status, answer) = self.send(&caller, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }
}

fn founder() -> &'static WorkspaceName {
    let role = DEMO_ROLES.iter().find(|role| role.id == "founder");
    &role.expect("the founder").workspace
}

#[tokio::test]
async fn the_founder_finds_the_entries_of_the_old_demo() {
    let server = demo_server().await;
    let (workspace, project) = server.role(founder(), WorkspaceKind::Demo).await;
    let path = format!("/v1/projects/{}/submissions", project.uuid());
    server.fill(&workspace).await;
    assert_eq!(server.answer_of(&workspace, path.clone()).await, json!([]));
    assert_eq!(server.run_fills().await, 1);

    let shown = by_destination(&server.answer_of(&workspace, path.clone()).await);
    let old = recorded();
    assert_eq!(shown.len(), 7);
    assert_eq!(
        shown.keys().collect::<Vec<_>>(),
        old.keys().collect::<Vec<_>>()
    );
    for (destination, entry) in &shown {
        for name in KEPT {
            assert_eq!(entry[name], old[destination][name], "{destination} {name}");
        }
    }
    // The recording has a name for each moment in place of the time: the days are those of the old seed.
    let days = |destination: &str| {
        let entry = &shown[destination];
        ["createdAt", "approvedAt", "updatedAt"].map(|name| days_ago(&entry[name]))
    };
    let expected = [
        ("directory:alternativeto", [Some(24), Some(22), Some(16)]),
        (
            "github:slavakurilyak/awesome-ai-agents",
            [Some(22), Some(20), Some(16)],
        ),
        (
            "github:hesreallyhim/awesome-claude-code",
            [Some(20), Some(18), Some(16)],
        ),
        (
            "github:0xnyk/awesome-hermes-agent",
            [Some(18), Some(16), Some(16)],
        ),
        (
            "github:vince-lam/awesome-local-llms",
            [Some(16), None, Some(16)],
        ),
        ("platform:changelog-news", [Some(14), Some(12), Some(8)]),
        ("platform:devhunt", [Some(12), None, Some(10)]),
    ];
    for (destination, moments) in expected {
        assert_eq!(days(destination), moments, "{destination}");
    }

    let profile = format!("/v1/projects/{}/profile", project.uuid());
    let profile = server.answer_of(&workspace, profile).await;
    assert_eq!(profile["name"], "Tidepool");
    assert_eq!(days_ago(&profile["updatedAt"]), Some(25));

    let mut steps = Vec::new();
    for entry in shown.values() {
        let id = entry["id"].as_str().expect("an id");
        let one = server.answer_of(&workspace, format!("{path}/{id}")).await;
        let events = one["events"].as_array().expect("events").clone();
        steps.extend(events.into_iter().map(|event| event["kind"].clone()));
    }
    assert_eq!(steps.len(), 21, "as many as the old seed wrote");
    let known = ["prepared", "approved", "sent", "checked", "skipped"];
    for kind in &steps {
        assert!(
            known.iter().any(|one| kind == one),
            "{kind} is no real step"
        );
    }
    let follows = server.host.jobs().len();
    assert_eq!(follows, 1, "no entry of the demo is followed");
}

#[tokio::test]
async fn the_same_job_once_more_changes_nothing() {
    let server = demo_server().await;
    let (workspace, project) = server.role(founder(), WorkspaceKind::Demo).await;
    server.fill(&workspace).await;
    server.run_fills().await;
    let path = format!("/v1/projects/{}/submissions", project.uuid());
    let before = server.answer_of(&workspace, path.clone()).await;

    assert_eq!(server.run_fills().await, 1, "the same job once more");
    assert_eq!(server.answer_of(&workspace, path).await, before);
}

#[tokio::test]
async fn other_workspaces_get_no_made_up_entries() {
    let server = demo_server().await;
    let lead = &DEMO_ROLES[0].workspace;
    let (other_role, _) = server.role(lead, WorkspaceKind::Demo).await;
    server.fill(&other_role).await;
    assert_eq!(server.run_fills().await, 0, "a role without a product");

    let (team, project) = server.role(founder(), WorkspaceKind::Team).await;
    server.fill(&team).await;
    assert_eq!(server.run_fills().await, 1);
    let path = format!("/v1/projects/{}/submissions", project.uuid());
    assert_eq!(
        server.answer_of(&team, path).await,
        json!([]),
        "no demo workspace"
    );
}
