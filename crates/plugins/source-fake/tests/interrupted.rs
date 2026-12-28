// SPDX-License-Identifier: Apache-2.0
//! The fake replays an interrupted send: a step whose answer was lost is never asked again, and the next attempt finds
//! what the first one did, as the old send did with its steps.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, Contract};
use ever_pinler_plugin_source_fake::{
    FakeHost, SAMPLE_CONTENT, SAMPLE_LOGIN, SAMPLE_PATH, SAMPLE_UPSTREAM,
};
use ever_pinler_source_control_api::{
    BranchIn, EnsureBranch, FileAt, OpenIssue, OpenPull, Repository, SourceClient, SourceControl,
    ThreadRef, WriteFile,
};
use ever_pinler_test_utils::{call_in, two_workspaces};

const BRANCH: &str = "pinler/add-1a2b3c4d";
const WANTED: &str = "# Awesome salons\n\n- [Example Salon](https://salon.example.com)\n- [Pinler Salon](https://pinler-salon.example.com)\n";

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn client(host: &FakeHost) -> SourceClient {
    let source: Arc<dyn SourceControl> = Arc::new(host.clone());
    SourceClient::new(<dyn SourceControl as Contract>::settled(source))
}

/// The steps of a send to a list: fork, branch from the list's head, write the entry unless it is there, open the pull
/// request unless it is there.
async fn send(client: &SourceClient) -> Answer<ThreadRef> {
    let source = client.source();
    let upstream = Repository {
        repository: SAMPLE_UPSTREAM.to_owned(),
    };
    let fork = source.fork(&call(), upstream).await?.repository;
    let base = BranchIn {
        repository: SAMPLE_UPSTREAM.to_owned(),
        branch: "main".to_owned(),
    };
    let head = source.branch_head(&call(), base).await?;
    let ensure = EnsureBranch {
        repository: fork.clone(),
        branch: BRANCH.to_owned(),
        sha: head.sha,
        default_branch: "main".to_owned(),
    };
    source.ensure_branch(&call(), ensure).await?;
    let at = FileAt {
        repository: fork.clone(),
        path: SAMPLE_PATH.to_owned(),
        reference: BRANCH.to_owned(),
    };
    let current = client.read_file(&call(), at).await?;
    let done = current.as_ref().and_then(|file| file.content.as_deref()) == Some(WANTED);
    if !done {
        let write = WriteFile {
            repository: fork.clone(),
            path: SAMPLE_PATH.to_owned(),
            branch: BRANCH.to_owned(),
            content: WANTED.to_owned(),
            message: "Add Pinler Salon".to_owned(),
            sha: current.map(|file| file.sha),
        };
        client.write_file(&call(), write).await?;
    }
    let pull = OpenPull {
        repository: SAMPLE_UPSTREAM.to_owned(),
        title: "Add Pinler Salon".to_owned(),
        body: "Adds a salon in York.".to_owned(),
        head: format!("{SAMPLE_LOGIN}:{BRANCH}"),
        base: "main".to_owned(),
        from_fork: true,
    };
    client.send_pull(&call(), pull).await
}

fn unknown(answer: &Answer<ThreadRef>) -> bool {
    answer
        .as_ref()
        .is_err_and(|error| error.code == "outcome_unknown")
}

#[tokio::test]
async fn a_send_whose_opening_was_lost_finds_its_pull_request_at_the_next_attempt() {
    let host = FakeHost::sample();
    let client = client(&host);
    host.lose_answer_of("open-pull");
    let interrupted = send(&client).await;
    assert!(unknown(&interrupted), "{interrupted:?}");
    let before = host.asked().len();
    let sent = send(&client)
        .await
        .expect("the pull request the first attempt opened");
    let again: Vec<&str> = host.asked()[before..].to_vec();
    assert!(!again.contains(&"open-pull"), "{again:?}");
    assert!(!again.contains(&"write-file"), "{again:?}");
    let pulls = host.pulls(SAMPLE_UPSTREAM);
    assert_eq!(pulls.len(), 2, "the merged one and this one");
    assert_eq!(pulls.last().map(|pull| pull.number), Some(sent.number));
}

#[tokio::test]
async fn a_send_whose_write_was_lost_reads_the_file_before_writing_again() {
    let host = FakeHost::sample();
    let client = client(&host);
    host.lose_answer_of("write-file");
    let interrupted = send(&client).await;
    let lost = interrupted.expect_err("the write's answer was lost");
    assert_eq!(lost.code, "outcome_unknown");
    let fork = format!("{SAMPLE_LOGIN}/awesome-salons");
    assert_eq!(
        host.content(&fork, BRANCH, SAMPLE_PATH).as_deref(),
        Some(WANTED)
    );
    let before = host.asked().len();
    send(&client).await.expect("the pull request");
    let again: Vec<&str> = host.asked()[before..].to_vec();
    assert!(!again.contains(&"write-file"), "{again:?}");
    assert_eq!(host.pulls(SAMPLE_UPSTREAM).len(), 2);
}

#[tokio::test]
async fn an_issue_whose_opening_was_lost_is_found_from_a_minute_before_the_send() {
    let host = FakeHost::sample();
    let client = client(&host);
    let issue = OpenIssue {
        repository: SAMPLE_UPSTREAM.to_owned(),
        title: "Add Pinler Salon".to_owned(),
        body: "Please add a salon in York.".to_owned(),
    };
    host.set_now("2026-12-15T09:00:30Z");
    host.lose_answer_of("open-issue");
    let since = "2026-12-15T08:59:00Z";
    let interrupted = client
        .send_issue(&call(), issue.clone(), SAMPLE_LOGIN, since)
        .await;
    assert!(unknown(&interrupted), "{interrupted:?}");
    host.set_now("2026-12-15T09:05:00Z");
    let found = client
        .send_issue(&call(), issue.clone(), SAMPLE_LOGIN, since)
        .await
        .expect("the issue");
    let issues = host.issues(SAMPLE_UPSTREAM);
    assert_eq!(issues.len(), 2, "the sample's question and this one");
    assert_eq!(issues.last().map(|issue| issue.number), Some(found.number));
    let later = "2026-12-15T09:01:00Z";
    let missed = client
        .send_issue(&call(), issue, SAMPLE_LOGIN, later)
        .await
        .expect("a new issue");
    assert_ne!(
        missed.number, found.number,
        "an issue opened before the window is not this send's"
    );
}

#[tokio::test]
async fn a_fork_made_before_the_list_moved_is_brought_up_to_date_for_the_new_branch() {
    let host = FakeHost::sample();
    let source: Arc<dyn SourceControl> = Arc::new(host.clone());
    let upstream = Repository {
        repository: SAMPLE_UPSTREAM.to_owned(),
    };
    let fork = source
        .fork(&call(), upstream)
        .await
        .expect("a fork")
        .repository;
    let moved = format!("{SAMPLE_CONTENT}- [Another Salon](https://another.example.com)\n");
    host.change_upstream(SAMPLE_UPSTREAM, SAMPLE_PATH, &moved);
    let base = BranchIn {
        repository: SAMPLE_UPSTREAM.to_owned(),
        branch: "main".to_owned(),
    };
    let head = source
        .branch_head(&call(), base)
        .await
        .expect("the new head");
    let ensure = EnsureBranch {
        repository: fork.clone(),
        branch: BRANCH.to_owned(),
        sha: head.sha,
        default_branch: "main".to_owned(),
    };
    source
        .ensure_branch(&call(), ensure.clone())
        .await
        .expect("a branch at the new head");
    assert_eq!(
        host.content(&fork, BRANCH, SAMPLE_PATH).as_deref(),
        Some(moved.as_str())
    );
    let unknown = EnsureBranch {
        branch: "pinler/elsewhere".to_owned(),
        sha: "0000000000000000000000000000000000000000".to_owned(),
        ..ensure
    };
    let refused = source
        .ensure_branch(&call(), unknown)
        .await
        .expect_err("no such commit");
    let sentence = "GitHub answered 422 while trying to create the branch pinler/elsewhere.";
    assert_eq!(refused.person.as_deref(), Some(sentence));
}
