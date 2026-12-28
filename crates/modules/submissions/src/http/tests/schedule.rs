// SPDX-License-Identifier: Apache-2.0
//! The scheduled check: a followed entry is read again once its interval passed, a check that fails waits a whole
//! interval, and the chain of checks ends with the entry.

use axum::http::Method;
use ever_pinler_core::principal::Workspace;
use ever_pinler_jobs::{Job, JobHandler as _};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use super::check::{LIST_ID, PULL, Sent, thread};
use super::{Server, Setup, built};
use crate::SubmissionsModule;
use crate::schedule::{CHECK_HOURS, CheckEntry};
use crate::tables::kinds::State as EntryState;

impl Server {
    /// A pull request of the project that was sent and is waiting, with its path.
    async fn waiting(&self, workspace: &Workspace, project: ProjectId) -> (String, String) {
        let change = json!({ "repository": "example-org/awesome-databases", "file": "README.md" });
        let sent = Sent {
            destination: LIST_ID,
            state: EntryState::Sent,
            change,
            receipt: ("pull-request", PULL, Some(12)),
        };
        let id = self.sent(workspace, project, sent).await;
        let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());
        (id, path)
    }

    /// The entry as it reads now.
    async fn entry(&self, workspace: &Workspace, path: &str) -> Value {
        let caller = operator_of(workspace);
        self.send(&caller, Method::GET, path, None).await.1
    }

    /// The queued checks of entries, leaving out the weekly look for new destinations.
    fn checks(&self) -> Vec<Job> {
        let jobs = self.host.jobs().into_iter();
        jobs.filter(|job| job.kind.as_str() == "check-submission")
            .collect()
    }

    /// Runs the newest queued check, as the worker would.
    async fn run_newest(&self) -> Job {
        let cx = self.host.context(&SubmissionsModule);
        let jobs = self.checks();
        let newest = jobs.last().cloned().expect("a queued check");
        CheckEntry.run(&cx, &newest).await.expect("the check ran");
        newest
    }
}

#[tokio::test]
async fn a_followed_entry_is_checked_again_once_its_interval_passed() {
    let settings = vec![(CHECK_HOURS, "2".to_owned())];
    let server = built(Setup {
        settings,
        ..Setup::default()
    })
    .await;
    let [acme, _] = two_workspaces();
    let project = server.project(&acme);
    let (id, path) = server.waiting(&acme, project).await;

    server
        .source
        .show_thread(Some(thread(true, false, Vec::new())));
    let (_, first) = server.check(&acme, &path).await;
    let jobs = server.checks();
    assert_eq!(jobs.len(), 1, "the check queued the next one");
    assert_eq!(jobs[0].kind.to_string(), "check-submission");
    assert_eq!(
        jobs[0].record.map(|record| record.to_string()),
        Some(id.clone())
    );

    server
        .source
        .show_thread(Some(thread(false, true, Vec::new())));
    server.run_newest().await;
    let early = server.entry(&acme, &path).await;
    assert_eq!(
        early["state"], "sent",
        "nothing is read before the interval"
    );
    assert_eq!(early["lastCheckedAt"], first["lastCheckedAt"]);

    server.host.clock().advance(Duration::hours(2));
    server
        .source
        .show_thread(Some(thread(true, false, Vec::new())));
    server.run_newest().await;
    let again = server.entry(&acme, &path).await;
    assert_eq!(again["state"], "sent");
    assert_ne!(again["lastCheckedAt"], first["lastCheckedAt"]);
    assert_eq!(server.checks().len(), 2, "the next check is queued");

    server.host.clock().advance(Duration::hours(2));
    server
        .source
        .show_thread(Some(thread(false, true, Vec::new())));
    server.run_newest().await;
    let merged = server.entry(&acme, &path).await;
    assert_eq!(merged["state"], "accepted");
    assert_eq!(
        server.checks().len(),
        2,
        "an accepted entry is not followed"
    );
}

#[tokio::test]
async fn a_check_that_fails_waits_a_whole_interval() {
    let server = built(Setup::default()).await;
    let [acme, _] = two_workspaces();
    let project = server.project(&acme);
    let (_, path) = server.waiting(&acme, project).await;
    server
        .source
        .show_thread(Some(thread(true, false, Vec::new())));
    server.check(&acme, &path).await;

    server.host.clock().advance(Duration::hours(6));
    server.source.set_reachable(false);
    server.run_newest().await;
    let failed = server.entry(&acme, &path).await;
    assert_eq!(failed["state"], "sent");
    assert_eq!(failed["error"], Value::Null);
    let stamped = failed["lastCheckedAt"].as_str().map(str::to_owned);
    assert_eq!(server.checks().len(), 2, "the next try is queued");

    server.host.clock().advance(Duration::hours(1));
    server.source.set_reachable(true);
    server.run_newest().await;
    let waited = server.entry(&acme, &path).await;
    assert_eq!(
        waited["lastCheckedAt"].as_str().map(str::to_owned),
        stamped,
        "the next try waits a whole interval"
    );
}
