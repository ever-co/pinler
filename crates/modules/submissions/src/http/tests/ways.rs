// SPDX-License-Identifier: Apache-2.0
//! A plugin that sends is off, or missing in this installation. That is no error: the entry goes out by hand and says
//! why, and what was sent before is looked after.

use axum::http::{Method, StatusCode};
use ever_pinler_core::name::PartId;
use ever_pinler_core::principal::Workspace;
use serde_json::{Value, json};
use time::Duration;

use super::Setup;
use super::check::{LIST_ID, PULL, Sent, thread};
use super::send::{Sender, message};
use crate::tables::kinds::State as EntryState;

const GITHUB: PartId = PartId::from_static("example.destination.github");
const SWITCHED_OFF: &str = "Sending through GitHub is switched off for this workspace. Send this entry from your agent or by hand.";
const NOT_INSTALLED: &str = "This installation has no plugin that sends through GitHub. Send this entry from your agent or by hand.";

impl Sender {
    /// The sentence the page shows in place of the button, or nothing while Pinler sends.
    async fn sending_off(&self) -> Value {
        let path = "/v1/github-connection";
        let (status, connection) = self.call(Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK, "{connection}");
        assert_eq!(connection["login"], "maker", "the account stays connected");
        connection["sendingOff"].clone()
    }

    /// The entry is refused with this sentence, and goes out by hand as it would without an account.
    async fn goes_out_by_hand(&self, entry: &str, why: &str) {
        let refused = self.send(entry).await;
        assert_eq!(message(&refused), (StatusCode::CONFLICT, Some(why)));
        let path = format!("{entry}/handoff");
        let (status, handoff) = self.call(Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{handoff}");
        let steps = handoff["steps"].as_array().map_or(0, Vec::len);
        assert!(steps > 3, "the steps of a pull request: {handoff}");
        let link = handoff["manualLink"].as_str().unwrap_or_default();
        assert!(link.contains("/edit/main/"), "{link}");
        let sent = json!({ "url": PULL });
        let path = format!("{entry}/result");
        let (status, recorded) = self.call(Method::POST, &path, Some(sent)).await;
        assert_eq!(status, StatusCode::OK, "{recorded}");
        assert_eq!(recorded["state"], "sent");
        assert_eq!(self.server.source.writes().pulls.len(), 0);
    }

    /// An entry that was sent before is accepted once its pull request is merged.
    async fn is_looked_after(&self, workspace: &Workspace) {
        let project = self.server.project(workspace);
        let sent = Sent {
            destination: LIST_ID,
            state: EntryState::Sent,
            change: json!({ "repository": "example-org/awesome-databases" }),
            receipt: ("pull-request", PULL, Some(12)),
        };
        let id = self.server.sent(workspace, project, sent).await;
        let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());
        let merged = thread(false, true, Vec::new());
        self.server.source.show_thread(Some(merged));
        let (status, checked) = self.server.check(workspace, &path).await;
        assert_eq!(status, StatusCode::OK, "{checked}");
        assert_eq!(checked["state"], "accepted");
    }
}

#[tokio::test]
async fn a_plugin_that_is_switched_off_leaves_the_way_by_hand_and_the_follow_up() {
    let sender = Sender::with(Setup::default()).await;
    sender.connect().await;
    assert_eq!(sender.sending_off().await, Value::Null);
    sender.server.host.switch(&GITHUB, false);
    assert_eq!(sender.sending_off().await, SWITCHED_OFF);
    let entry = sender.approved().await;
    sender.goes_out_by_hand(&entry, SWITCHED_OFF).await;
    sender.is_looked_after(&sender.acme).await;
    sender.server.host.switch(&GITHUB, true);
    assert_eq!(sender.sending_off().await, Value::Null);
}

#[tokio::test]
async fn an_installation_without_the_plugin_leaves_the_way_by_hand_and_the_follow_up() {
    let sender = Sender::with(Setup {
        without_github: true,
        ..Setup::default()
    })
    .await;
    sender.connect().await;
    assert_eq!(sender.sending_off().await, NOT_INSTALLED);
    let entry = sender.approved().await;
    sender.goes_out_by_hand(&entry, NOT_INSTALLED).await;
    sender.is_looked_after(&sender.acme).await;
}

#[tokio::test]
async fn an_entry_that_was_going_out_when_the_plugin_was_switched_off_comes_back() {
    let sender = Sender::with(Setup::default()).await;
    sender.connect().await;
    let entry = sender.approved().await;
    let (_, sending) = sender.send(&entry).await;
    assert_eq!(sending["state"], "sending", "{sending}");
    sender.server.host.switch(&GITHUB, false);
    let back = sender.run_send(&entry).await;
    assert_eq!(back["state"], "approved");
    assert_eq!(back["error"], SWITCHED_OFF);
    assert_eq!(sender.server.source.writes().pulls.len(), 0);
    sender.goes_out_by_hand(&entry, SWITCHED_OFF).await;
}

#[tokio::test]
async fn a_pull_request_an_interrupted_send_opened_is_found_while_the_plugin_is_off() {
    let sender = Sender::with(Setup::default()).await;
    sender.connect().await;
    let entry = sender.approved().await;
    sender.server.source.lose_next_pull();
    sender.send(&entry).await;
    assert_eq!(sender.run_send(&entry).await["state"], "sending");
    sender.server.host.switch(&GITHUB, false);
    sender.server.host.clock().advance(Duration::minutes(2));
    let sent = sender.run_send(&entry).await;
    assert_eq!(sent["state"], "sent", "{sent}");
    assert_eq!(sender.server.source.writes().pulls.len(), 1);
}
