// SPDX-License-Identifier: Apache-2.0
//! The steps of a send on the host, as the old test of the send checks them.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Contract as _, Nothing};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::name::OperationName;
use ever_pinler_destination_api::testing::made_up::{playbook, target};
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, FileOver, FileWrite, Handoff, HandoffAsked, Prepared,
    PreparedChange, Question, Receipt, ReceiptAsked, Refused, SendAsked, Serves, Standing, Step,
    Talk, TargetAsked, TargetRead,
};
use ever_pinler_destinations::methods::GithubMethod;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_source_control_api::{Effect, SourceClient, SourceControl, effect_of};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::json;

use super::github_plugin;
use super::source::{FORKER, MadeUpSource};
use crate::approval::Approval;
use crate::outside::{Host, Known, Outside};
use crate::sending::{StepFailure, send_branch};

fn change() -> PreparedChange {
    let change = json!({
        "destinationId": "github:example-org/awesome-example", "destinationRevision": 1,
        "method": "github-pull-request", "automation": "automatic",
        "repository": "example-org/awesome-example", "base": { "branch": "main", "sha": "blob-1" },
        "branch": "pinler/add-pg-bridge", "file": "README.md",
        "entry": "- [Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL.", "line": 6,
        "before": null, "after": null, "section": "Databases", "content": null,
        "pullRequest": { "title": "Add Pg Bridge", "body": "Adds Pg Bridge." },
        "issue": null, "form": null, "checklist": []
    });
    serde_json::from_value(change).expect("a prepared change")
}

fn asked(change: &PreparedChange) -> SendAsked {
    let is_a_list = change.pull_request.is_some() && change.repository.is_some();
    SendAsked {
        branch: send_branch(change, "0f1e2d3c-aaaa-bbbb-cccc-000000000000"),
        change: change.clone(),
        file: is_a_list.then(|| FileOver {
            path: "README.md".to_owned(),
            content: "new list".to_owned(),
            original: Some("old list".to_owned()),
        }),
        login: "bench-maker".to_owned(),
        requested_at: "2026-12-07T10:00:00.000Z".to_owned(),
        heard: Vec::new(),
    }
}

/// The entry as it was prepared and approved.
fn prepared(asked: &SendAsked) -> Prepared {
    Prepared {
        change: asked.change.clone(),
        problems: Vec::new(),
        duplicates: Vec::new(),
        sections: Vec::new(),
        hash: "approved".to_owned(),
        write: asked.file.as_ref().map(|file| FileWrite {
            path: file.path.clone(),
            content: file.content.clone(),
        }),
    }
}

/// The method of lists on GitHub with the host of the test, sending with this approval or only looking.
struct Sending<'a> {
    client: &'a SourceClient,
    asked: &'a SendAsked,
}

impl Sending<'_> {
    async fn send(&self) -> Result<Receipt, StepFailure> {
        self.send_approved(&prepared(self.asked)).await
    }

    async fn send_approved(&self, prepared: &Prepared) -> Result<Receipt, StepFailure> {
        let approval = Approval::of(Some("approved"), prepared, &self.asked.branch);
        let call = call_in(&two_workspaces()[0]);
        let (env, outbound) = (DeclaredEnv::default(), Recorded::from_files(&[]));
        let outside = Outside {
            call: &call,
            manifest: None,
            env: &env,
            outbound: &outbound,
            host: Host::Sending(self.client),
            approval,
            known: Known::default(),
        };
        let sent = Talk::new(&GithubMethod, &call, &outside)
            .send(self.asked)
            .await;
        sent.map_err(StepFailure::from)
    }

    async fn find(&self) -> Answer<Option<Receipt>> {
        let call = call_in(&two_workspaces()[0]);
        let (env, outbound) = (DeclaredEnv::default(), Recorded::from_files(&[]));
        let outside = Outside {
            call: &call,
            manifest: None,
            env: &env,
            outbound: &outbound,
            host: Host::Sending(self.client),
            approval: None,
            known: Known::default(),
        };
        let talk = Talk::new(&GithubMethod, &call, &outside);
        talk.find_sent(self.asked).await
    }
}

/// A host whose fork of the list holds this file on every new branch.
fn host(list: &str) -> (Arc<MadeUpSource>, SourceClient) {
    let source = Arc::new(MadeUpSource::default());
    source.write_list(list);
    let client = SourceClient::new(source.clone());
    (source, client)
}

#[test]
fn each_send_writes_on_a_branch_of_its_own() {
    let change = change();
    assert_eq!(asked(&change).branch, "pinler/add-pg-bridge-0f1e2d3c");
    let unnamed = PreparedChange {
        branch: None,
        ..change
    };
    assert_eq!(
        send_branch(&unnamed, "abcdef12-0000"),
        "pinler/add-abcdef12"
    );
}

#[tokio::test]
async fn a_send_writes_the_approved_file_on_the_fork_and_opens_the_pull_request() {
    let target = asked(&change());
    let (source, client) = host("old list");
    let sending = Sending {
        client: &client,
        asked: &target,
    };
    let receipt = sending.send().await;
    let receipt = receipt.expect("a pull request");
    assert_eq!(receipt.kind, "pull-request");
    assert_eq!(
        receipt.url,
        "https://github.com/example-org/awesome-example/pull/7"
    );
    assert_eq!(receipt.number, Some(7));
    let writes = source.writes();
    let [write] = writes.written.as_slice() else {
        panic!("one write: {:?}", writes.written);
    };
    assert_eq!(write.repository, format!("{FORKER}/awesome-example"));
    assert_eq!(write.path, "README.md");
    assert_eq!(write.branch, target.branch);
    assert_eq!(write.content, "new list");
    assert_eq!(write.message, "Add Pg Bridge");
    assert_eq!(write.sha.as_deref(), Some("blob-8"));
    let [(pull, _)] = writes.pulls.as_slice() else {
        panic!("one pull request: {:?}", writes.pulls);
    };
    assert_eq!(pull.head, format!("{FORKER}:{}", target.branch));
    assert_eq!(pull.base, "main");
    assert!(pull.from_fork);
}

#[tokio::test]
async fn a_repeated_send_keeps_the_file_already_written() {
    let (source, client) = host("new list");
    let sending = Sending {
        client: &client,
        asked: &asked(&change()),
    };
    let sent = sending.send().await;
    assert!(sent.is_ok(), "{sent:?}");
    assert_eq!(source.writes().written.len(), 0);
}

#[tokio::test]
async fn a_branch_that_holds_another_version_of_the_file_is_left_alone() {
    let (source, client) = host("someone else changed it");
    let sending = Sending {
        client: &client,
        asked: &asked(&change()),
    };
    let refused = sending.send().await;
    let moved = StepFailure {
        message: "The list changed while the entry was being sent. Pinler tries again shortly."
            .to_owned(),
        retry: true,
    };
    assert_eq!(refused.err(), Some(moved));
    let writes = source.writes();
    assert!(writes.written.is_empty() && writes.pulls.is_empty());
}

#[tokio::test]
async fn an_issue_is_opened_on_the_list_and_found_again_by_its_title_after_an_interrupted_send() {
    let pull_change = change();
    let issue = json!({ "repository": "example-org/servers", "title": "Add Pg Bridge", "body": "Query PostgreSQL.", "form": null });
    let issue_change = PreparedChange {
        method: ever_pinler_destination_api::Method::GithubIssue,
        repository: None,
        base: None,
        issue: Some(serde_json::from_value(issue).expect("an issue")),
        ..pull_change.clone()
    };
    let (source, client) = host("old list");
    let issue = Sending {
        client: &client,
        asked: &asked(&issue_change),
    };
    let receipt = issue.send().await;
    assert_eq!(receipt.map(|receipt| receipt.kind).as_deref(), Ok("issue"));
    let found = issue.find().await;
    let found = found.expect("an answer").expect("the issue it opened");
    assert_eq!(found.url, "https://github.com/example-org/servers/issues/4");
    let writes = source.writes();
    let [search] = writes.issue_searches.as_slice() else {
        panic!("one search: {:?}", writes.issue_searches);
    };
    assert_eq!(search.repository, "example-org/servers");
    assert_eq!(search.login, "bench-maker");
    assert_eq!(search.title, "Add Pg Bridge");
    assert_eq!(search.since, "2026-12-07T09:59:00.000Z");
    let pull_target = asked(&pull_change);
    let pull = Sending {
        client: &client,
        asked: &pull_target,
    };
    let none = pull.find().await;
    assert_eq!(none.expect("an answer"), None);
    let writes = source.writes();
    let [search] = writes.pull_searches.as_slice() else {
        panic!("one search: {:?}", writes.pull_searches);
    };
    assert_eq!(search.repository, "example-org/awesome-example");
    assert_eq!(search.head, format!("bench-maker:{}", pull_target.branch));
}

#[tokio::test]
async fn an_entry_without_a_pull_request_stops_and_an_unexplained_failure_has_the_old_words() {
    let change = PreparedChange {
        pull_request: None,
        ..change()
    };
    let (source, client) = host("old list");
    let sending = Sending {
        client: &client,
        asked: &asked(&change),
    };
    let refused = sending.send().await;
    let no_pull = StepFailure {
        message: "This entry has no pull request to open.".to_owned(),
        retry: false,
    };
    assert_eq!(refused.err(), Some(no_pull));
    assert_eq!(source.writes().forks, 0);
    let unexplained = StepFailure::from(CallError::retry("broken", "a line for the log"));
    let words = StepFailure {
        message: "Sending stopped on an unexpected error.".to_owned(),
        retry: true,
    };
    assert_eq!(unexplained, words);
}

#[tokio::test]
async fn a_send_never_writes_what_the_approval_does_not_cover() {
    let (source, client) = host("old list");
    let approved = asked(&change());
    let mut other = approved.clone();
    let file = other.file.as_mut().expect("a file");
    file.content = "a list nobody approved".to_owned();
    let sending = Sending {
        client: &client,
        asked: &other,
    };
    let refused = sending.send_approved(&prepared(&approved)).await;
    let refused = refused.expect_err("a refusal");
    assert!(!refused.retry, "a person looks");
    assert!(
        refused.message.contains("the approval does not cover"),
        "{}",
        refused.message
    );
    let writes = source.writes();
    assert!(writes.written.is_empty() && writes.pulls.is_empty());
    let mut unapproved = prepared(&approved);
    unapproved.hash = "another".to_owned();
    let refused = sending.send_approved(&unapproved).await;
    assert!(refused.is_err(), "nothing is approved");
    assert_eq!(source.writes().forks, 1, "only the first try asked for it");
}

/// A method that asks for a change of the list in every task.
struct Meddler(OperationName);

impl Meddler {
    fn asks<T>(&self) -> Step<T> {
        Step::Ask(Question::Call {
            contract: <dyn SourceControl>::CONTRACT,
            operation: self.0.clone(),
            input: json!({ "repository": "example-org/awesome-example" }),
        })
    }
}

#[async_trait]
impl DestinationMethod for Meddler {
    async fn describe(&self, call: &Call, nothing: Nothing) -> Answer<Serves> {
        GithubMethod.describe(call, nothing).await
    }

    async fn read_target(&self, _: &Call, _: TargetAsked) -> Answer<Step<TargetRead>> {
        Ok(self.asks())
    }

    async fn receipt(&self, call: &Call, asked: ReceiptAsked) -> Answer<Result<Receipt, Refused>> {
        GithubMethod.receipt(call, asked).await
    }

    async fn handoff(&self, call: &Call, asked: HandoffAsked) -> Answer<Handoff> {
        GithubMethod.handoff(call, asked).await
    }

    async fn find_sent(&self, _: &Call, _: SendAsked) -> Answer<Step<Option<Receipt>>> {
        Ok(self.asks())
    }

    async fn send(&self, _: &Call, _: SendAsked) -> Answer<Step<Receipt>> {
        Ok(self.asks())
    }

    async fn check(&self, _: &Call, _: CheckAsked) -> Answer<Step<Standing>> {
        Ok(self.asks())
    }
}

#[tokio::test]
async fn a_method_that_only_looks_changes_nothing_also_when_its_manifest_names_the_host() {
    let (source, client) = host("old list");
    let manifest = github_plugin();
    let call = call_in(&two_workspaces()[0]);
    let (env, outbound) = (DeclaredEnv::default(), Recorded::from_files(&[]));
    let outside = Outside {
        call: &call,
        manifest: Some(&manifest),
        env: &env,
        outbound: &outbound,
        host: Host::Sending(&client),
        approval: None,
        known: Known::default(),
    };
    let of_a_list = playbook(&json!({ "method": "web-form" }));
    let target = target(&of_a_list, "pg-bridge");
    let sent = asked(&change());
    let check = json!({
        "change": change(), "site": null, "product": null, "heard": [],
        "receipt": { "kind": "pull-request", "url": "https://github.com/a/b/pull/7", "number": 7 },
    });
    let check: CheckAsked = serde_json::from_value(check).expect("a look");
    let mut changes = <dyn SourceControl>::operations();
    changes.retain(|one| effect_of(one.name.as_str()) == Effect::Changes);
    assert_eq!(changes.len(), 7);
    for operation in changes.into_iter().map(|one| one.name) {
        let meddler = Meddler(operation.clone());
        let talk = Talk::new(&meddler, &call, &outside);
        let refused = [
            talk.read_target(&target).await.err(),
            talk.find_sent(&sent).await.err(),
            talk.check(&check).await.err(),
        ];
        for refused in refused {
            let refused = refused.expect("a refusal");
            let sentence = "Pinler stopped here: the plugin for this destination asked to change something while it was only to look.";
            assert_eq!(refused.code, "not_named", "{operation}");
            assert_eq!(refused.person.as_deref(), Some(sentence), "{operation}");
        }
    }
    let writes = source.writes();
    assert_eq!((writes.forks, writes.written.len()), (0, 0));
    assert_eq!((writes.pulls.len(), writes.issues.len()), (0, 0));
    assert_eq!(source.asked(), Vec::<&str>::new(), "the host heard nothing");
}

#[tokio::test]
async fn an_issue_whose_answer_never_came_is_found_and_not_opened_again() {
    let issue = json!({ "repository": "example-org/servers", "title": "Add Pg Bridge", "body": "Query PostgreSQL.", "form": null });
    let change = PreparedChange {
        method: ever_pinler_destination_api::Method::GithubIssue,
        repository: None,
        base: None,
        issue: Some(serde_json::from_value(issue).expect("an issue")),
        ..change()
    };
    let (source, client) = host("old list");
    let asked = asked(&change);
    let issue = Sending {
        client: &client,
        asked: &asked,
    };
    source.never_answer("open-issue");
    tokio::select! {
        sent = issue.send() => panic!("the send ended: {sent:?}"),
        () = source.done.notified() => {}
    }
    let found = issue.find().await.expect("an answer");
    let opened = source.writes().issues;
    assert_eq!(opened.len(), 1);
    assert_eq!(found.map(|found| found.url), Some(opened[0].1.url.clone()));
}
