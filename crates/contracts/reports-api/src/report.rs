// SPDX-License-Identifier: Apache-2.0
//! The report of topic gaps: its questions, their samples and the evidence of each.

use std::collections::BTreeMap;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{Bucket, RunId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// The id of the report every installation has.
pub const TOPIC_GAPS: &str = "answer-topic-gaps";

/// How many questions a page holds when nobody says it.
pub const DEFAULT_GROUPS: u32 = 50;

/// How many questions a page holds at most.
pub const MAX_GROUPS: u32 = 200;

/// How many samples of each question are shown when nobody says it.
pub const DEFAULT_EVIDENCE: u32 = 3;

/// How many samples of each question are shown at most.
pub const MAX_EVIDENCE: u32 = 20;

/// Which part of the report of a project is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct TopicGapsAsked {
    /// The project.
    pub project: ProjectId,
    /// How many questions, the most samples first: 1 to [`MAX_GROUPS`].
    pub groups: u32,
    /// How many samples of each question, the newest first: 1 to [`MAX_EVIDENCE`].
    pub evidence: u32,
}

impl TopicGapsAsked {
    /// The first questions of a project, each with the newest samples, as a page shows them when nobody says more.
    #[must_use]
    pub const fn first(project: ProjectId) -> Self {
        Self {
            project,
            groups: DEFAULT_GROUPS,
            evidence: DEFAULT_EVIDENCE,
        }
    }

    /// Refuses a size outside its limits. Whoever implements [`crate::Reports`] asks this first.
    pub fn check(&self) -> Answer<()> {
        if !(1..=MAX_GROUPS).contains(&self.groups) {
            let log = format!(
                "{} questions, and 1 to {MAX_GROUPS} are answered",
                self.groups
            );
            return Err(CallError::permanent("out_of_range", log));
        }
        if !(1..=MAX_EVIDENCE).contains(&self.evidence) {
            let log = format!(
                "{} samples of a question, and 1 to {MAX_EVIDENCE} are answered",
                self.evidence
            );
            return Err(CallError::permanent("out_of_range", log));
        }
        Ok(())
    }
}

/// One sample of a question: an answer in a run, and where its evidence stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReportEvidence {
    /// The run that holds the answer.
    pub run: RunId,
    /// The position of the answer among the findings of the run.
    pub position: u32,
    /// The supplier.
    pub provider: String,
    /// The engine as written, or nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// When the run was stored, to the microsecond.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub recorded_at: OffsetDateTime,
    /// Where the answer falls.
    pub bucket: Bucket,
    /// The position of the finding that counts own pages, when that one finding belongs to this answer alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_position: Option<u32>,
    /// For [`Bucket::CompetingNoOwned`], the position of the first competitor's link: a page of the run opens there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub citation_position: Option<u32>,
    /// For [`Bucket::CompetingNoOwned`], the host of that link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub citation_host: Option<String>,
}

/// A question of the report, with its samples.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReportGroup {
    /// Who the question is among the others of a report: 64 hexadecimal digits in lower case. The web page asks for
    /// one question by it.
    pub key: String,
    /// The question.
    pub question: String,
    /// The engine, for a report grouped by question and engine. Nothing for the topic gaps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// How many samples it has, also those beyond `evidence`.
    pub samples: u64,
    /// The newest samples, then by run and position.
    pub evidence: Vec<ReportEvidence>,
}

/// A page of the report of topic gaps of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TopicGaps {
    /// How many samples of the project fall in each bucket, every bucket named, also with 0. It counts every sample of
    /// the project, not only those of the questions.
    pub coverage: BTreeMap<Bucket, u64>,
    /// How many questions the report has, also those beyond the page.
    pub total_groups: u64,
    /// The questions with the most samples first, then by question and engine in the order of their bytes.
    pub groups: Vec<ReportGroup>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn sizes_outside_their_limits_are_refused() {
        let project = ProjectId(Uuid::nil());
        assert!(TopicGapsAsked::first(project).check().is_ok());
        for (groups, evidence) in [(0, 3), (MAX_GROUPS + 1, 3), (50, 0), (50, MAX_EVIDENCE + 1)] {
            let asked = TopicGapsAsked {
                project,
                groups,
                evidence,
            };
            assert!(
                asked.check().is_err(),
                "{groups} questions, {evidence} samples"
            );
        }
    }

    #[test]
    fn a_page_keeps_its_form() {
        let evidence = ReportEvidence {
            run: RunId(Uuid::nil()),
            position: 2,
            provider: "answer-search".to_owned(),
            engine: Some("chat".to_owned()),
            recorded_at: datetime!(2026-03-02 09:00:00.123456 UTC),
            bucket: Bucket::CompetingNoOwned,
            coverage_position: None,
            citation_position: Some(4),
            citation_host: Some("rival.example.com".to_owned()),
        };
        let group = ReportGroup {
            key: "0".repeat(64),
            question: "Where to buy oat milk?".to_owned(),
            engine: None,
            samples: 7,
            evidence: vec![evidence],
        };
        let page = TopicGaps {
            coverage: Bucket::ALL.into_iter().map(|bucket| (bucket, 1)).collect(),
            total_groups: 12,
            groups: vec![group],
        };
        let written = serde_json::to_value(&page).expect("a page");
        let expected = json!({
            "coverage": {
                "competing-no-owned": 1, "owned-cited": 1, "other-sources": 1, "empty-list": 1,
                "partial-list": 1, "missing-list": 1, "unattributed": 1, "no-answer": 1,
            },
            "total_groups": 12,
            "groups": [{
                "key": "0".repeat(64),
                "question": "Where to buy oat milk?",
                "samples": 7,
                "evidence": [{
                    "run": "00000000-0000-0000-0000-000000000000",
                    "position": 2,
                    "provider": "answer-search",
                    "engine": "chat",
                    "recorded_at": "2026-03-02T09:00:00.123456Z",
                    "bucket": "competing-no-owned",
                    "citation_position": 4,
                    "citation_host": "rival.example.com",
                }],
            }],
        });
        assert_eq!(written, expected);
        let read: TopicGaps = serde_json::from_value(written).expect("read back");
        assert_eq!(read, page);
    }
}
