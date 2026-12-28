// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a source-control host over a made-up GitHub API, every failure sentence included.
//! Reads go out with the operator's read token, the steps of an account with the token the workspace connected, and
//! nothing of an account goes out without one.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops where its made-up API cannot go on"
)]

mod bench;

use std::sync::Arc;

use bench::{GitHubBench, LOGIN, MadeUp, PATH, READ, TOKEN, UPSTREAM, handle, source};
use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_plugin_api::plugin::{Plugin, Verified};
use ever_pinler_plugin_source_github::GitHub;
use ever_pinler_source_control_api::testing::conformance;
use ever_pinler_source_control_api::{
    BranchIn, EnsureBranch, FindIssue, OpenIssue, PathIn, ReleasesOf, Repository, RepositoryCounts,
    SourceClient, WriteFile,
};
use ever_pinler_test_utils::{call_in, two_workspaces};

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn repository(name: &str) -> Repository {
    Repository {
        repository: name.to_owned(),
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_source_control_host() {
    let github = MadeUp::sample();
    conformance::source(&GitHubBench(github.clone())).await;
    let pulls = github.pulls(UPSTREAM);
    let numbers: Vec<u64> = pulls.iter().map(|(number, _)| *number).collect();
    assert_eq!(
        numbers,
        [1, 3],
        "one pull request a round, each interrupted send included"
    );
}

#[tokio::test]
async fn reads_carry_the_read_token_and_steps_the_connected_one() {
    let github = MadeUp::sample();
    let source = source(Some(TOKEN), github.clone());
    let facts = source.facts(&call(), repository(UPSTREAM)).await;
    assert!(facts.expect("facts").is_some());
    let identity = source
        .identify(&call(), Nothing {})
        .await
        .expect("the account");
    assert_eq!(identity.login, LOGIN);
    assert_eq!(identity.scopes, ["public_repo", "read:user"]);
    let tokens: Vec<(String, Option<String>)> = github
        .asked()
        .into_iter()
        .map(|(method, route, token)| (format!("{method} {route}"), token))
        .collect();
    let read = Some(READ.to_owned());
    let connected = Some(TOKEN.to_owned());
    let expected = [
        ("GET /repos/lists/awesome-salons".to_owned(), read.clone()),
        ("GET /repos/lists/awesome-salons/releases".to_owned(), read),
        ("GET /user".to_owned(), connected),
    ];
    assert_eq!(tokens, expected);
}

#[tokio::test]
async fn it_counts_without_reading_who_is_counted() {
    let github = MadeUp::sample();
    let source = source(None, github.clone());
    let counts = source.counts(&call(), repository(UPSTREAM)).await;
    let expected = RepositoryCounts {
        stars: Some(12),
        forks: Some(3),
        open_issues: Some(5),
        contributors: Some(40),
    };
    assert_eq!(counts, Ok(Some(expected)));
    assert_eq!(github.asked().len(), 2, "forty people are one request");

    let newest = ReleasesOf {
        repository: UPSTREAM.to_owned(),
        limit: 10,
    };
    let releases = source.releases(&call(), newest).await;
    let releases = releases.expect("an answer").expect("releases");
    let told: Vec<(&str, Option<&str>)> = releases
        .iter()
        .map(|release| (release.version.as_str(), release.title.as_deref()))
        .collect();
    assert_eq!(told, [("v2.0", Some("Autumn")), ("v1.0", None)], "no draft");
}

#[tokio::test]
async fn without_a_connected_token_it_reads_and_sends_nothing() {
    let github = MadeUp::sample();
    let source = source(None, github.clone());
    let client = SourceClient::new(Arc::clone(&source));
    let path = PathIn {
        repository: UPSTREAM.to_owned(),
        path: PATH.to_owned(),
    };
    let file = client.file(&call(), path).await.expect("a file");
    assert!(
        file.is_some(),
        "a workspace that never connected still reads"
    );
    let asked = github.asked().len();

    let fork = source.fork(&call(), repository(UPSTREAM)).await;
    let refused = fork.expect_err("no fork without a token");
    assert_eq!(refused.kind, Failure::Halt);
    let sentence =
        "GitHub refused the connected token. Connect GitHub again under Workspace providers.";
    assert_eq!(refused.person.as_deref(), Some(sentence));
    let identify = source.identify(&call(), Nothing {}).await;
    assert_eq!(identify.expect_err("no account").code, "token_refused");
    assert_eq!(
        github.asked().len(),
        asked,
        "nothing of an account went out"
    );
}

#[tokio::test]
async fn a_fork_made_long_ago_is_brought_up_to_date_only_when_the_branch_cannot_be_made() {
    let github = MadeUp::sample();
    let source = source(Some(TOKEN), github.clone());
    let fork = source
        .fork(&call(), repository(UPSTREAM))
        .await
        .expect("a fork");
    let main = BranchIn {
        repository: UPSTREAM.to_owned(),
        branch: "main".to_owned(),
    };
    let before = source
        .branch_head(&call(), main.clone())
        .await
        .expect("a head");
    let later = WriteFile {
        repository: UPSTREAM.to_owned(),
        path: "salons/two.md".to_owned(),
        branch: "main".to_owned(),
        content: "Salon Two\n".to_owned(),
        message: "Add a salon upstream".to_owned(),
        sha: None,
    };
    source
        .write_file(&call(), later)
        .await
        .expect("the list moved on");
    let after = source.branch_head(&call(), main).await.expect("a head");
    assert_ne!(after.sha, before.sha);

    let asked = github.asked().len();
    let ensure = EnsureBranch {
        repository: fork.repository.clone(),
        branch: "pinler/add-salon".to_owned(),
        sha: after.sha,
        default_branch: "main".to_owned(),
    };
    let made = source.ensure_branch(&call(), ensure.clone()).await;
    assert_eq!(made, Ok(Nothing {}));
    let fork_route = format!("/repos/{}", fork.repository);
    let steps: Vec<String> = github.asked()[asked..]
        .iter()
        .map(|(method, route, _)| format!("{method} {}", route.replace(&fork_route, "")))
        .collect();
    let expected = [
        "POST /git/refs",
        "GET /git/ref/heads/pinler/add-salon",
        "POST /merge-upstream",
        "POST /git/refs",
    ];
    assert_eq!(steps, expected);

    let asked = github.asked().len();
    let kept = source.ensure_branch(&call(), ensure).await;
    assert_eq!(kept, Ok(Nothing {}));
    let steps = github.asked().len() - asked;
    assert_eq!(
        steps, 2,
        "a branch that is there is kept without an update of the fork"
    );
}

#[tokio::test]
async fn an_issue_is_found_again_by_its_account_title_and_time() {
    let github = MadeUp::sample();
    let source = source(Some(TOKEN), github.clone());
    let issue = OpenIssue {
        repository: UPSTREAM.to_owned(),
        title: "Add Salon Three".to_owned(),
        body: "Please add Salon Three.".to_owned(),
    };
    let opened = source.open_issue(&call(), issue).await.expect("an issue");
    let find = |since: &str, title: &str, login: &str| FindIssue {
        repository: UPSTREAM.to_owned(),
        login: login.to_owned(),
        title: title.to_owned(),
        since: since.to_owned(),
    };
    let just_before = find("2026-12-21T09:59:00.000Z", "Add Salon Three", LOGIN);
    let found = source
        .find_issue(&call(), just_before)
        .await
        .expect("a list");
    assert_eq!(found.map(|found| found.number), Some(opened.number));
    let misses = [
        find("2026-12-21T10:01:00Z", "Add Salon Three", LOGIN),
        find("2026-12-21T09:59:00Z", "Add Salon Four", LOGIN),
        find("2026-12-21T09:59:00Z", "Add Salon Three", "someone-else"),
    ];
    for miss in misses {
        let found = source
            .find_issue(&call(), miss.clone())
            .await
            .expect("a list");
        assert_eq!(found, None, "{miss:?}");
    }
}

#[tokio::test]
async fn the_saved_token_is_checked_with_github() {
    let github = MadeUp::sample();
    let works = GitHub.verify(handle(Some(TOKEN), github.clone())).await;
    let note = "The token acts as ada-example on GitHub.".to_owned();
    assert_eq!(works, Ok(Verified::Works { note: Some(note) }));
    let refused = GitHub
        .verify(handle(Some("made-up-revoked-token"), github))
        .await;
    let sentence = "GitHub refused this token. Check that it was copied whole and has not expired.";
    assert_eq!(
        refused,
        Ok(Verified::Refused {
            sentence: sentence.to_owned()
        })
    );
}
