// SPDX-License-Identifier: Apache-2.0
//! What every source of stored answers holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_source() {
//!     conformance::history(&RecordedBench::new()).await;
//! }
//! ```

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_core::contract::{Call, Failure};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{AnswerHistory, HistoryCount, HistoryPage, LARGEST_PAGE, StoredAnswer};

/// What the suite needs of the source it tests.
pub trait Bench: Send + Sync {
    /// The source under test, with its other side played by the bench.
    fn history(&self) -> Arc<dyn AnswerHistory>;

    /// A project with at least three stored answers.
    fn project(&self) -> String;

    /// A project the source knows nothing of.
    fn empty_project(&self) -> String;
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn page(project: &str, cursor: Option<String>, limit: u32) -> HistoryPage {
    HistoryPage {
        project: project.to_owned(),
        cursor,
        limit,
    }
}

/// Runs the whole suite against one source, in both forms.
pub async fn history(bench: &dyn Bench) {
    for (form, history) in both_forms::<dyn AnswerHistory>(bench.history()) {
        let all = it_pages_every_answer_once_in_order(&*history, &bench.project(), form).await;
        it_counts_what_it_pages(&*history, &bench.project(), &all, form).await;
        a_cursor_gives_the_same_page_again(&*history, &bench.project(), form).await;
        it_refuses_a_page_out_of_range(&*history, &bench.project(), form).await;
        it_refuses_a_cursor_it_did_not_give(&*history, &bench.project(), form).await;
        an_unknown_project_has_nothing(&*history, &bench.empty_project(), form).await;
    }
}

async fn every_page(history: &dyn AnswerHistory, project: &str, limit: u32) -> Vec<StoredAnswer> {
    let mut all = Vec::new();
    let mut cursor = None;
    for _ in 0..10_000 {
        let listed = history.list(&call(), page(project, cursor, limit)).await;
        let listed = listed.expect("a page");
        let count = listed.answers.len();
        assert!(
            count <= usize::try_from(limit).expect("a count"),
            "a page longer than its limit"
        );
        all.extend(listed.answers);
        let Some(next) = listed.next else {
            return all;
        };
        assert!(count > 0, "an empty page with a page after it");
        cursor = Some(next);
    }
    panic!("the pages never end");
}

async fn it_pages_every_answer_once_in_order(
    history: &dyn AnswerHistory,
    project: &str,
    form: Form,
) -> Vec<StoredAnswer> {
    let all = every_page(history, project, 2).await;
    assert!(
        all.len() >= 3,
        "{form:?}: the bench names a project with three answers"
    );
    let ids: BTreeSet<&str> = all.iter().map(|one| one.source_id.as_str()).collect();
    assert_eq!(ids.len(), all.len(), "{form:?}: an answer on two pages");
    let mut sorted = all.clone();
    crate::in_order(&mut sorted);
    assert_eq!(
        all, sorted,
        "{form:?}: the answers come by the time they were asked"
    );
    for one in &all {
        assert!(
            !one.prompt.trim().is_empty(),
            "{form:?}: {} has no question",
            one.source_id
        );
        assert!(
            one.received_at >= one.asked_at,
            "{form:?}: {} came before it was asked",
            one.source_id
        );
    }
    let whole = every_page(history, project, LARGEST_PAGE).await;
    assert_eq!(whole, all, "{form:?}: the size of a page changes nothing");
    all
}

async fn it_counts_what_it_pages(
    history: &dyn AnswerHistory,
    project: &str,
    all: &[StoredAnswer],
    form: Form,
) {
    let count = |since| HistoryCount {
        project: project.to_owned(),
        since,
    };
    let counted = history.count(&call(), count(None)).await.expect("a count");
    assert_eq!(
        counted,
        u64::try_from(all.len()).expect("a count"),
        "{form:?}"
    );
    let middle = all[all.len() / 2].asked_at;
    let later = all.iter().filter(|one| one.asked_at >= middle).count();
    let counted = history
        .count(&call(), count(Some(middle)))
        .await
        .expect("a count");
    assert_eq!(
        counted,
        u64::try_from(later).expect("a count"),
        "{form:?}: since {middle}"
    );
}

async fn a_cursor_gives_the_same_page_again(
    history: &dyn AnswerHistory,
    project: &str,
    form: Form,
) {
    let first = history
        .list(&call(), page(project, None, 1))
        .await
        .expect("a page");
    let next = first.next.expect("more than one answer");
    let second = history
        .list(&call(), page(project, Some(next.clone()), 1))
        .await;
    let again = history.list(&call(), page(project, Some(next), 1)).await;
    assert_eq!(
        second, again,
        "{form:?}: the same cursor gives the same page"
    );
}

async fn it_refuses_a_page_out_of_range(history: &dyn AnswerHistory, project: &str, form: Form) {
    for limit in [0, LARGEST_PAGE + 1] {
        let listed = history.list(&call(), page(project, None, limit)).await;
        let refused = listed.expect_err("out of range");
        assert_eq!(
            refused.kind,
            Failure::Permanent,
            "{form:?}: a page of {limit}"
        );
    }
}

async fn it_refuses_a_cursor_it_did_not_give(
    history: &dyn AnswerHistory,
    project: &str,
    form: Form,
) {
    let made_up = Some("not-a-cursor-of-this-source".to_owned());
    let listed = history.list(&call(), page(project, made_up, 2)).await;
    let refused = listed.expect_err("a made-up cursor");
    assert_eq!(refused.kind, Failure::Permanent, "{form:?}");
}

async fn an_unknown_project_has_nothing(history: &dyn AnswerHistory, project: &str, form: Form) {
    let listed = history.list(&call(), page(project, None, 10)).await;
    let listed = listed.expect("an empty page");
    assert_eq!(listed.answers, Vec::new(), "{form:?}");
    assert_eq!(listed.next, None, "{form:?}");
    let count = HistoryCount {
        project: project.to_owned(),
        since: None,
    };
    assert_eq!(history.count(&call(), count).await, Ok(0), "{form:?}");
}
