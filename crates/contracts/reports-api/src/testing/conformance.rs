// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_report_reads_as_the_contract_says() {
//!     conformance::reading(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! How questions are grouped, keyed and ordered is the rule of the module, proven by its own tests on recorded keys. The
//! suite holds what a reader may count on: the page sizes, the order of questions and samples, the counts that add up,
//! and the workspace.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_test_utils::{CountedIds, call_in, two_workspaces};

use crate::{
    Bucket, MAX_EVIDENCE, MAX_GROUPS, ProjectId, Reports, TopicGaps, TopicGapsAsked,
    project_not_found,
};

/// What a suite needs of the thing it tests: its service, and projects to ask about.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn reports(&self) -> Arc<dyn Reports>;

    /// A project of this workspace whose report has at least three questions with at least two samples each.
    async fn project_with_gaps(&self, workspace: &Workspace) -> ProjectId;

    /// A project of this workspace without a stored answer.
    async fn project_without_answers(&self, workspace: &Workspace) -> ProjectId;
}

async fn read(
    bench: &impl Bench,
    workspace: &Workspace,
    asked: TopicGapsAsked,
) -> Result<TopicGaps, Problem> {
    let answer = bench.reports().topic_gaps(&call_in(workspace), asked).await;
    answer.expect("an answer")
}

fn is_key(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A whole report holds what its counts say, in the order the contract names.
fn assert_whole(report: &TopicGaps) {
    assert_eq!(
        report.coverage.len(),
        Bucket::ALL.len(),
        "every bucket is named"
    );
    assert_eq!(
        report.groups.len() as u64,
        report.total_groups,
        "every question is on the page"
    );
    let samples: u64 = report.groups.iter().map(|group| group.samples).sum();
    assert_eq!(
        Some(&samples),
        report.coverage.get(&Bucket::CompetingNoOwned),
        "each gap is one sample of its bucket"
    );
    let keys: BTreeSet<&str> = report
        .groups
        .iter()
        .map(|group| group.key.as_str())
        .collect();
    assert_eq!(keys.len(), report.groups.len(), "a key names one question");
    for pair in report.groups.windows(2) {
        assert!(pair[0].samples >= pair[1].samples, "the most samples first");
    }
    for group in &report.groups {
        assert!(is_key(&group.key), "{}", group.key);
        assert_eq!(group.engine, None, "the gaps are grouped by question");
        assert_eq!(
            group.evidence.len() as u64,
            group.samples.min(u64::from(MAX_EVIDENCE))
        );
        for pair in group.evidence.windows(2) {
            assert!(
                pair[0].recorded_at >= pair[1].recorded_at,
                "the newest sample first"
            );
        }
        for evidence in &group.evidence {
            assert_eq!(evidence.bucket, Bucket::CompetingNoOwned);
            assert!(
                evidence.citation_position.is_some(),
                "a gap points at the competitor's link"
            );
        }
    }
}

/// A page is the beginning of the whole report: the first questions, each with its newest samples.
pub async fn reading(bench: &impl Bench) {
    let [acme, _] = two_workspaces();
    let project = bench.project_with_gaps(&acme).await;
    let everything = TopicGapsAsked {
        project,
        groups: MAX_GROUPS,
        evidence: MAX_EVIDENCE,
    };
    let whole = read(bench, &acme, everything)
        .await
        .expect("the whole report");
    assert!(whole.total_groups >= 3, "{} questions", whole.total_groups);
    assert_whole(&whole);

    let small = TopicGapsAsked {
        project,
        groups: 2,
        evidence: 1,
    };
    let page = read(bench, &acme, small).await.expect("a page");
    assert_eq!(page.coverage, whole.coverage);
    assert_eq!(
        page.total_groups, whole.total_groups,
        "the count holds the questions beyond the page"
    );
    assert_eq!(page.groups.len(), 2);
    for (shown, all) in page.groups.iter().zip(&whole.groups) {
        assert_eq!(
            (&shown.key, &shown.question, shown.samples),
            (&all.key, &all.question, all.samples)
        );
        assert_eq!(shown.evidence, all.evidence[..1]);
    }
}

/// A project with no answer has a report with nothing in it.
pub async fn empty(bench: &impl Bench) {
    let [acme, _] = two_workspaces();
    let project = bench.project_without_answers(&acme).await;
    let report = read(bench, &acme, TopicGapsAsked::first(project))
        .await
        .expect("a report");
    let zeros = Bucket::ALL.into_iter().map(|bucket| (bucket, 0)).collect();
    assert_eq!(report.coverage, zeros);
    assert_eq!(report.total_groups, 0);
    assert_eq!(report.groups, Vec::new());
}

/// A project of another workspace is not found, in the words for one that does not exist.
pub async fn isolation(bench: &impl Bench) {
    let [acme, birch] = two_workspaces();
    let project = bench.project_with_gaps(&acme).await;
    let nobody = ProjectId(CountedIds::nth(0xDEAD));
    let foreign = read(bench, &birch, TopicGapsAsked::first(project)).await;
    assert_eq!(foreign, Err(project_not_found()));
    let missing = read(bench, &acme, TopicGapsAsked::first(nobody)).await;
    assert_eq!(missing, Err(project_not_found()));
}

/// Sizes outside their limits are refused before anything is read.
pub async fn limits(bench: &impl Bench) {
    let [acme, _] = two_workspaces();
    let project = bench.project_with_gaps(&acme).await;
    let reports = bench.reports();
    for (groups, evidence) in [(0, 1), (MAX_GROUPS + 1, 1), (1, 0), (1, MAX_EVIDENCE + 1)] {
        let asked = TopicGapsAsked {
            project,
            groups,
            evidence,
        };
        let answer = reports.topic_gaps(&call_in(&acme), asked).await;
        assert!(answer.is_err(), "{groups} questions, {evidence} samples");
    }
}
