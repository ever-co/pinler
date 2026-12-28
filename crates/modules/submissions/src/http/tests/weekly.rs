// SPDX-License-Identifier: Apache-2.0
//! The weekly summary: a project with an enabled rule gets one record of its week in seven days, whose run raises the
//! alert when an entry stands elsewhere; a quiet week is recorded and raises none.

use std::sync::Arc;

use ever_pinler_alerts_api::testing::FakeAlertRules;
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::name::AlertKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_jobs::{Job, JobHandler as _};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use super::check::{PULL, research};
use super::ranking::LIST;
use super::summary::Happened;
use super::{Server, Setup, built};
use crate::SubmissionsModule;
use crate::tables::kinds::State as EntryState;
use crate::weekly::{Summarise, task};

/// The rule for the weekly summary of the first project of a test in this workspace.
fn rule(workspace: &Workspace) -> Arc<FakeAlertRules> {
    let project = CountedIds::default().next();
    let rules = json!({ "about": "One rule.", "rules": [
        { "workspace": workspace.id, "project": project, "kind": "submissions-weekly", "channel": "inbox", "enabled": true },
    ] });
    let fake = FakeAlertRules::from_file(&rules.to_string());
    Arc::new(fake.unwrap_or_else(|error| panic!("{error}")))
}

impl Server {
    /// The queued summaries.
    fn summaries(&self) -> Vec<Job> {
        let jobs = self.host.jobs().into_iter();
        jobs.filter(|job| job.kind.as_str() == "summarise-submissions")
            .collect()
    }

    /// One turn of the task that finds the projects whose summary is due.
    async fn find_due(&self) {
        let cx = self.host.context(&SubmissionsModule);
        task().handler.run(&cx).await.expect("the task ran");
    }

    /// Runs the newest queued summary, as the worker would.
    async fn summarise(&self) {
        let cx = self.host.context(&SubmissionsModule);
        let newest = self.summaries().pop().expect("a queued summary");
        Summarise.run(&cx, &newest).await.expect("the summary ran");
    }
}

/// The records of the research, as JSON.
fn records(asked: &[String]) -> Vec<Value> {
    let records = asked.iter().filter_map(|one| one.strip_prefix("record "));
    records
        .map(|one| serde_json::from_str(one).unwrap_or_else(|error| panic!("{error}")))
        .collect()
}

#[tokio::test]
async fn a_weekly_summary_records_the_week_and_alerts_only_when_entries_changed() {
    let [acme, _] = two_workspaces();
    let (recorded, rules) = (research(&acme), rule(&acme));
    let server = built(Setup {
        research: Some(recorded.clone()),
        alert_rules: Some(rules.clone()),
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let quiet: ProjectId = server.project(&acme);
    let sent = EntryState::Sent;
    let entry = server.in_state(&acme, project, LIST, sent).await;
    let hour = Duration::hours(1);
    server
        .went_out(&acme, project, entry, TEST_NOW - hour)
        .await;

    server.find_due().await;
    let queued = server.summaries();
    let about: Vec<_> = queued.iter().map(|job| job.record).collect();
    assert_eq!(
        about,
        [Some(project.uuid())],
        "only the project with a rule, not {quiet:?}"
    );
    server.summarise().await;
    let first = records(&recorded.asked()).pop().expect("a record");
    assert_eq!(first["capability"], "submission-digest");
    assert_eq!(first["trigger"], "submissions-weekly");
    let digest = format!("digest:{}", project.uuid());
    assert_eq!(first["series_key"], digest);
    assert_eq!(
        first["observations"],
        json!([{ "kind": "submission", "label": "Awesome Databases", "value": "sent", "url": PULL,
            "details": { "submissionId": entry, "destinationId": LIST, "from": null } }])
    );

    server.host.clock().advance(Duration::days(1));
    server.find_due().await;
    assert_eq!(server.summaries().len(), 1, "one summary a week");
    server.summarise().await;
    assert_eq!(records(&recorded.asked()).len(), 1, "also when asked twice");

    let at = TEST_NOW + Duration::days(2);
    let listed = Happened::new("checked", EntryState::Listed, at);
    server.happened(&acme, project, entry, listed).await;
    server.host.clock().advance(Duration::days(6));
    server.find_due().await;
    server.summarise().await;
    let second = records(&recorded.asked()).pop().expect("a record");
    let told = &second["observations"][0];
    assert_eq!(
        [&told["value"], &told["details"]["from"]],
        ["listed", "sent"]
    );
    assert_eq!(second["input"]["since"], first["input"]["until"]);

    server.host.clock().advance(Duration::days(7));
    server.find_due().await;
    server.summarise().await;
    let all = records(&recorded.asked());
    assert_eq!(all.len(), 3, "a quiet week is recorded");
    let third = all.last().expect("a record");
    assert_eq!(third["observations"], json!([]));
    assert_eq!(third["trigger"], Value::Null, "and raises no alert");

    let weekly = AlertKind::from_static("submissions-weekly");
    rules.set_enabled(project, &weekly, false);
    server.host.clock().advance(Duration::days(7));
    server.find_due().await;
    assert_eq!(server.summaries().len(), 3, "a paused rule asks for none");
}

#[tokio::test]
async fn without_alerts_or_research_there_is_no_summary() {
    let [acme, _] = two_workspaces();
    let alone = built(Setup::default()).await;
    alone.find_due().await;
    assert_eq!(alone.summaries().len(), 0);
    let server = built(Setup {
        alert_rules: Some(rule(&acme)),
        ..Setup::default()
    })
    .await;
    server.project(&acme);
    server.find_due().await;
    assert_eq!(server.summaries().len(), 0, "no place to keep the week");
}
