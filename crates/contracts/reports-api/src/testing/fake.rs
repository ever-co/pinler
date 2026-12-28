// SPDX-License-Identifier: Apache-2.0
//! `reports` in memory.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::Duration;

use crate::{
    Bucket, ProjectId, ReportEvidence, ReportGroup, Reports, RunId, TopicGaps, TopicGapsAsked,
    project_not_found,
};

/// The service of `reports` without a database: each project answers the whole report it was given, cut to the page
/// asked. A copy shares the same reports.
#[derive(Clone, Default)]
pub struct FakeReports {
    reports: Arc<Mutex<BTreeMap<(WorkspaceId, ProjectId), TopicGaps>>>,
}

impl FakeReports {
    /// No project yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The whole report of a project of a workspace: every question with every sample, in the order of the report.
    pub fn add(&self, workspace: WorkspaceId, project: ProjectId, report: TopicGaps) {
        self.reports().insert((workspace, project), report);
    }

    fn reports(&self) -> MutexGuard<'_, BTreeMap<(WorkspaceId, ProjectId), TopicGaps>> {
        self.reports.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl std::fmt::Debug for FakeReports {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "FakeReports({})", self.reports().len())
    }
}

/// The page of a whole report.
fn cut(whole: &TopicGaps, asked: TopicGapsAsked) -> TopicGaps {
    let groups = whole.groups.iter().take(asked.groups as usize);
    let groups = groups.map(|group| ReportGroup {
        evidence: group
            .evidence
            .iter()
            .take(asked.evidence as usize)
            .cloned()
            .collect(),
        ..group.clone()
    });
    TopicGaps {
        coverage: whole.coverage.clone(),
        total_groups: whole.total_groups,
        groups: groups.collect(),
    }
}

#[async_trait]
impl Reports for FakeReports {
    async fn topic_gaps(
        &self,
        call: &Call,
        asked: TopicGapsAsked,
    ) -> Answer<Result<TopicGaps, Problem>> {
        asked.check()?;
        let workspace = call.scope()?.workspace();
        let reports = self.reports();
        let found = reports.get(&(workspace, asked.project));
        Ok(found
            .map(|whole| cut(whole, asked))
            .ok_or_else(project_not_found))
    }
}

/// The key of a made-up question: its number in 64 hexadecimal digits.
fn key_of(count: u32) -> String {
    format!("{count:064x}")
}

/// A made-up sample of question `question`, the newest for `age` 0.
fn sample(question: u32, age: u32) -> ReportEvidence {
    let run = RunId(CountedIds::nth(u64::from(question) * 100 + u64::from(age)));
    ReportEvidence {
        run,
        position: age,
        provider: "answer-search".to_owned(),
        engine: Some("chat".to_owned()),
        recorded_at: TEST_NOW - Duration::hours(i64::from(age)),
        bucket: Bucket::CompetingNoOwned,
        coverage_position: None,
        citation_position: Some(age + 1),
        citation_host: Some(format!("rival{question}.example.com")),
    }
}

/// A whole made-up report with `questions` questions: question `n` has `questions - n + 1` samples, the newest first.
#[must_use]
pub fn made_up_gaps(questions: u32) -> TopicGaps {
    let groups = (1..=questions).map(|number| {
        let samples = questions - number + 1;
        ReportGroup {
            key: key_of(number),
            question: format!("Question {number:03} about oat milk?"),
            engine: None,
            samples: u64::from(samples),
            evidence: (0..samples).map(|age| sample(number, age)).collect(),
        }
    });
    let groups: Vec<ReportGroup> = groups.collect();
    let gaps: u64 = groups.iter().map(|group| group.samples).sum();
    let coverage = Bucket::ALL.into_iter().map(|bucket| {
        let count = if bucket == Bucket::CompetingNoOwned {
            gaps
        } else {
            2
        };
        (bucket, count)
    });
    TopicGaps {
        coverage: coverage.collect(),
        total_groups: u64::from(questions),
        groups,
    }
}
