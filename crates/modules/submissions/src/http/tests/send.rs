// SPDX-License-Identifier: Apache-2.0
//! Pinler sends an approved entry with the connected account, once, at a slow pace, as the old test of the send checks
//! it: the send runs as a job, finds what an interrupted try opened, gives back an entry whose list changed, stops
//! when the account is gone, and needs a person once the host refuses.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::principal::{Principal, Workspace};
use ever_pinler_jobs::{Job, JobEnd, JobHandler as _};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use super::check::LIST_ID;
use super::parts::{MemoryParts, OpenVault};
use super::source::{FORKER, LIST};
use super::{Server, Setup, built, the_profile};
use crate::SubmissionsModule;
use crate::send_job::SendEntry;
use crate::sending::{SEND_ATTEMPTS, SENDS_PER_DAY};

const TOKEN_PATH: &str = "/v1/github-connection";

pub(super) struct Sender {
    pub(super) server: Server,
    pub(super) acme: Workspace,
    caller: Principal,
}

impl Sender {
    async fn new(sends_per_day: Option<&str>) -> Self {
        let settings = sends_per_day.map(|value| (SENDS_PER_DAY, value.to_owned()));
        Self::with(Setup {
            settings: settings.into_iter().collect(),
            ..Setup::default()
        })
        .await
    }

    /// A server that can keep an account, with what the test adds.
    pub(super) async fn with(setup: Setup) -> Self {
        let setup = Setup {
            parts: Some(Arc::new(MemoryParts::default())),
            vault: Some(Arc::new(OpenVault)),
            ..setup
        };
        let server = built(setup).await;
        let [acme, _] = two_workspaces();
        let caller = operator_of(&acme);
        Self {
            server,
            acme,
            caller,
        }
    }

    pub(super) async fn connect(&self) {
        let source = &self.server.source;
        source.identify_as(Some(("maker", &["public_repo"])));
        let token = format!("ghp_{}", "f".repeat(36));
        let body = json!({ "token": token });
        let (status, connected) = self.call(Method::PUT, TOKEN_PATH, Some(body)).await;
        assert_eq!(
            (status, connected["login"].clone()),
            (StatusCode::OK, json!("maker"))
        );
    }

    pub(super) async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.server.send(&self.caller, method, path, body).await
    }

    /// An approved entry for the made-up list, in a project of its own, with its path.
    pub(super) async fn approved(&self) -> String {
        let project = self.server.project(&self.acme);
        let profile = format!("/v1/projects/{}/profile", project.uuid());
        self.call(Method::PUT, &profile, Some(the_profile())).await;
        let entries = format!("/v1/projects/{}/submissions", project.uuid());
        let asked = json!({ "destinationId": LIST_ID, "section": "Relational" });
        let (status, draft) = self.call(Method::POST, &entries, Some(asked)).await;
        assert_eq!(status, StatusCode::CREATED, "{draft}");
        let path = format!("{entries}/{}", draft["id"].as_str().unwrap_or_default());
        let approval = json!({ "contentHash": draft["contentHash"] });
        let (_, done) = self
            .call(Method::POST, &format!("{path}/approve"), Some(approval))
            .await;
        assert_eq!(done["state"], "approved", "{done}");
        path
    }

    pub(super) async fn send(&self, path: &str) -> (StatusCode, Value) {
        self.call(Method::POST, &format!("{path}/send"), None).await
    }

    pub(super) async fn read(&self, path: &str) -> Value {
        self.call(Method::GET, path, None).await.1
    }

    fn newest_send(&self) -> Job {
        let jobs = self.server.host.jobs();
        let mut sends = jobs
            .iter()
            .filter(|job| job.kind.as_str() == "send-submission");
        sends.next_back().cloned().expect("a queued send")
    }

    /// Runs the newest queued send, as the worker would, and reads the entry after it.
    pub(super) async fn run_send(&self, path: &str) -> Value {
        let cx = self.server.host.context(&SubmissionsModule);
        let ran = SendEntry.run(&cx, &self.newest_send()).await;
        ran.expect("the send ran");
        self.read(path).await
    }

    /// Runs the newest queued send, and stops it when the host has done this write and not answered yet, as when the
    /// process ends there. The job stays as it is, so the worker takes it again.
    async fn stop_send_after(&self, step: &'static str) {
        let source = &self.server.source;
        source.never_answer(step);
        let cx = self.server.host.context(&SubmissionsModule);
        let job = self.newest_send();
        tokio::select! {
            ran = SendEntry.run(&cx, &job) => panic!("the send ended before {step}: {ran:?}"),
            () = source.done.notified() => {}
        }
    }
}

pub(super) fn message(answer: &(StatusCode, Value)) -> (StatusCode, Option<&str>) {
    (answer.0, answer.1["message"].as_str())
}

#[tokio::test]
async fn pinler_sends_an_approved_entry_with_the_connected_account_once_at_a_slow_pace() {
    let sender = Sender::new(None).await;
    let one = sender.approved().await;
    let unconnected = sender.send(&one).await;
    let sentence = "Connect a GitHub account under Workspace providers before sending.";
    assert_eq!(
        message(&unconnected),
        (StatusCode::CONFLICT, Some(sentence))
    );
    sender.connect().await;

    let source = &sender.server.source;
    source.lose_next_pull();
    let (status, sending) = sender.send(&one).await;
    assert_eq!(
        (status, sending["state"].clone()),
        (StatusCode::OK, json!("sending"))
    );
    let (status, again) = sender.send(&one).await;
    assert_eq!(
        (status, again["state"].clone()),
        (StatusCode::OK, json!("sending")),
        "asking twice changes nothing"
    );
    let interrupted = sender.run_send(&one).await;
    assert_eq!(interrupted["state"], "sending");
    let error = interrupted["error"].as_str().unwrap_or_default();
    assert!(error.contains("502"), "{error}");
    sender.server.host.clock().advance(Duration::minutes(2));
    let sent = sender.run_send(&one).await;
    assert_eq!(sent["state"], "sent", "{sent}");
    assert_eq!(sent["route"], "connection");
    let writes = source.writes();
    assert_eq!(
        writes.pulls.len(),
        1,
        "the retry found the pull request instead of opening a second one"
    );
    let receipt = json!({ "kind": "pull-request", "url": "https://github.com/example-org/awesome-databases/pull/7", "number": 7 });
    assert_eq!(sent["receipt"], receipt);
    let id = one.rsplit('/').next().unwrap_or_default();
    let change_branch = sent["change"]["branch"].as_str().unwrap_or("pinler/add");
    let branch = format!("{change_branch}-{}", &id[..8]);
    let (pull, _) = &writes.pulls[0];
    assert_eq!(pull.head, format!("{FORKER}:{branch}"));
    assert_eq!(pull.base, "main");
    let key = format!("{FORKER}/awesome-databases:{branch}");
    let list = writes.branches.get(&key).cloned().unwrap_or_default();
    assert!(
        list.contains("- [Pg Bridge](https://pg-bridge.example.com) - Query PostgreSQL"),
        "{list}"
    );
    assert_eq!(list.lines().count(), LIST.lines().count() + 1);
    let repeated = sender.send(&one).await;
    assert_eq!(
        message(&repeated),
        (
            StatusCode::CONFLICT,
            Some("Approve the entry before sending it.")
        )
    );

    let two = sender.approved().await;
    let paced = sender.send(&two).await;
    let sentence = "This GitHub account reached its limit of new entries: 1 in 24 hours. Pinler paces new entries so a list never sees a burst from one person. Send this one tomorrow.";
    assert_eq!(message(&paced), (StatusCode::CONFLICT, Some(sentence)));
}

#[tokio::test]
async fn a_list_that_changed_a_refused_fork_and_a_lost_account_each_stop_the_send() {
    let sender = Sender::new(Some("5")).await;
    sender.connect().await;
    let source = &sender.server.source;

    let changed = sender.approved().await;
    let longer = LIST.replace(
        "## Relational\n\n",
        "## Relational\n\n- [Aardvark](https://aardvark.example.com) - Indexes logs.\n",
    );
    source.write_list(&longer);
    let (_, sending) = sender.send(&changed).await;
    assert_eq!(sending["state"], "sending");
    let back = sender.run_send(&changed).await;
    assert_eq!(back["state"], "draft");
    let sentence = "The list changed since you approved this entry. Review it again.";
    assert_eq!(back["error"], sentence);
    assert_eq!(back["approvedHash"], Value::Null);
    assert_eq!(source.writes().pulls.len(), 0);
    source.write_list(LIST);

    let refused = sender.approved().await;
    source.refuse_fork(true);
    sender.send(&refused).await;
    let uncertain = sender.run_send(&refused).await;
    assert_eq!(uncertain["state"], "uncertain");
    let error = uncertain["error"].as_str().unwrap_or_default();
    assert!(error.contains("did not let this account fork"), "{error}");
    source.refuse_fork(false);
    let (_, retried) = sender.send(&refused).await;
    assert_eq!(retried["state"], "sending");
    assert_eq!(sender.run_send(&refused).await["state"], "sent");
    assert_eq!(source.writes().pulls.len(), 1);

    let stopped = sender.approved().await;
    let (_, sending) = sender.send(&stopped).await;
    assert_eq!(sending["state"], "sending");
    let (status, _) = sender.call(Method::DELETE, TOKEN_PATH, None).await;
    assert_eq!(status, StatusCode::OK);
    let back = sender.run_send(&stopped).await;
    assert_eq!(back["state"], "approved");
    let sentence = "The GitHub account was disconnected before the entry went out. Connect it again, then send.";
    assert_eq!(back["error"], sentence);
    assert_eq!(source.writes().pulls.len(), 1);
}

#[tokio::test]
async fn pinler_sends_only_to_a_list_that_lets_it() {
    let sender = Sender::new(None).await;
    sender.connect().await;
    let project = sender.server.project(&sender.acme);
    let profile = format!("/v1/projects/{}/profile", project.uuid());
    sender
        .call(Method::PUT, &profile, Some(the_profile()))
        .await;
    let entries = format!("/v1/projects/{}/submissions", project.uuid());
    let asked = json!({ "destinationId": "directory:example" });
    let (status, draft) = sender.call(Method::POST, &entries, Some(asked)).await;
    assert_eq!(status, StatusCode::CREATED, "{draft}");
    let path = format!("{entries}/{}", draft["id"].as_str().unwrap_or_default());
    let not_approved = sender.send(&path).await;
    let sentence = "Approve the entry before sending it.";
    assert_eq!(
        message(&not_approved),
        (StatusCode::CONFLICT, Some(sentence))
    );
    let approval = json!({ "contentHash": draft["contentHash"] });
    let (_, done) = sender
        .call(Method::POST, &format!("{path}/approve"), Some(approval))
        .await;
    assert_eq!(done["state"], "approved", "{done}");
    let own = sender.send(&path).await;
    let sentence = "This list asks contributors to open their own pull request or issue. Send it from your agent or by hand.";
    assert_eq!(message(&own), (StatusCode::CONFLICT, Some(sentence)));
    assert_eq!(sender.server.source.writes().pulls.len(), 0);
}

#[tokio::test]
async fn a_send_that_gave_up_leaves_the_entry_for_a_person_to_send_again() {
    let sender = Sender::new(None).await;
    sender.connect().await;
    let path = sender.approved().await;
    let (_, sending) = sender.send(&path).await;
    assert_eq!(sending["state"], "sending");
    let cx = sender.server.host.context(&SubmissionsModule);
    let jobs = sender.server.host.jobs();
    let mut sends = jobs
        .iter()
        .filter(|job| job.kind.as_str() == "send-submission");
    let job = sends.next_back().expect("a queued send");
    let end = JobEnd::Failed {
        log: "the database went away".to_owned(),
    };
    SendEntry
        .ended(&cx, job, &end)
        .await
        .expect("the end was recorded");
    let entry = sender.read(&path).await;
    assert_eq!(entry["state"], "uncertain");
    assert_eq!(entry["error"], "Sending stopped on an unexpected error.");
    let (_, again) = sender.send(&path).await;
    assert_eq!(
        again["state"], "sending",
        "an uncertain entry is sent again without counting twice"
    );
    assert_eq!(sender.run_send(&path).await["state"], "sent");
}

#[tokio::test]
async fn a_process_that_stops_between_a_write_and_its_answer_sends_nothing_twice() {
    for step in ["fork", "ensure-branch", "write-file", "open-pull"] {
        let sender = Sender::new(None).await;
        sender.connect().await;
        let path = sender.approved().await;
        sender.send(&path).await;
        sender.stop_send_after(step).await;
        assert_eq!(sender.read(&path).await["state"], "sending", "{step}");
        let sent = sender.run_send(&path).await;
        assert_eq!(sent["state"], "sent", "{step}: {sent}");
        let writes = sender.server.source.writes();
        assert_eq!(writes.pulls.len(), 1, "{step}: one pull request");
        assert_eq!(writes.written.len(), 1, "{step}: one version of the file");
        assert_eq!(writes.branches.len(), 1, "{step}: one branch");
        assert_eq!(
            sent["receipt"]["url"],
            json!(writes.pulls[0].1.url),
            "{step}"
        );
    }
}

#[tokio::test]
async fn while_nobody_can_say_what_went_out_nothing_is_sent_and_a_person_decides() {
    let sender = Sender::new(None).await;
    sender.connect().await;
    let path = sender.approved().await;
    sender.send(&path).await;
    sender.stop_send_after("open-pull").await;
    let source = &sender.server.source;
    source.set_reachable(false);
    let forks = source.writes().forks;
    for _ in 1..SEND_ATTEMPTS {
        assert_eq!(sender.run_send(&path).await["state"], "sending");
        sender.server.host.clock().advance(Duration::minutes(2));
    }
    let given_up = sender.run_send(&path).await;
    assert_eq!(given_up["state"], "uncertain", "{given_up}");
    let writes = source.writes();
    assert_eq!((writes.pulls.len(), writes.forks), (1, forks));

    source.set_reachable(true);
    sender.send(&path).await;
    let sent = sender.run_send(&path).await;
    assert_eq!(sent["state"], "sent", "the person asked again: {sent}");
    assert_eq!(source.writes().pulls.len(), 1, "what went out was found");
}
