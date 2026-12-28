// SPDX-License-Identifier: Apache-2.0
//! What the two routes answer, in the words the old reports used.

use std::collections::BTreeMap;

use ever_pinler_research_data_api::{Bucket, ClassifiedAnswer};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::definitions::Definition;
use crate::key::postgres_time;
use crate::reading::{Group, Page, Report};

/// Where an answer falls, by what its run tells of the sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum BucketName {
    /// A complete source list cited a competitor and no page of the project.
    CompetingNoOwned,
    /// A page of the project was cited.
    OwnedCited,
    /// Other sources were cited.
    OtherSources,
    /// The source list was complete and empty.
    EmptyList,
    /// The supplier gave part of the source list.
    PartialList,
    /// The supplier gave no source list.
    MissingList,
    /// The sources cannot be tied to the answer.
    Unattributed,
    /// The engine returned no answer.
    NoAnswer,
}

impl From<Bucket> for BucketName {
    fn from(bucket: Bucket) -> Self {
        match bucket {
            Bucket::CompetingNoOwned => Self::CompetingNoOwned,
            Bucket::OwnedCited => Self::OwnedCited,
            Bucket::OtherSources => Self::OtherSources,
            Bucket::EmptyList => Self::EmptyList,
            Bucket::PartialList => Self::PartialList,
            Bucket::MissingList => Self::MissingList,
            Bucket::Unattributed => Self::Unattributed,
            Bucket::NoAnswer => Self::NoAnswer,
        }
    }
}

/// A page of the reports a project can be read with, by id.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ReportList {
    pub(crate) reports: Vec<Definition>,
    /// How many there are.
    pub(crate) total: u64,
    pub(crate) limit: u64,
    pub(crate) offset: u64,
}

/// How many answers fall in each bucket, since the first.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct Coverage {
    competing_no_owned: u64,
    owned_cited: u64,
    other_sources: u64,
    empty_list: u64,
    partial_list: u64,
    missing_list: u64,
    unattributed: u64,
    no_answer: u64,
}

impl Coverage {
    pub(crate) fn of(counts: &BTreeMap<Bucket, u64>) -> Self {
        let count = |bucket| counts.get(&bucket).copied().unwrap_or_default();
        Self {
            competing_no_owned: count(Bucket::CompetingNoOwned),
            owned_cited: count(Bucket::OwnedCited),
            other_sources: count(Bucket::OtherSources),
            empty_list: count(Bucket::EmptyList),
            partial_list: count(Bucket::PartialList),
            missing_list: count(Bucket::MissingList),
            unattributed: count(Bucket::Unattributed),
            no_answer: count(Bucket::NoAnswer),
        }
    }
}

/// One stored answer of a group, and where to find it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Evidence {
    /// The run that holds it.
    run_id: Uuid,
    /// Its place among the findings of the run.
    answer_index: u32,
    /// The finding that counts pages of the project, when it belongs to this answer alone.
    #[schema(required = true)]
    coverage_index: Option<u32>,
    /// For a competing citation, the place of the first link to a competitor.
    #[schema(required = true)]
    citation_index: Option<u32>,
    /// For a competing citation, the host of that link.
    #[schema(required = true)]
    citation_host: Option<String>,
    /// The engine as written.
    #[schema(required = true)]
    engine: Option<String>,
    /// The supplier.
    provider_id: String,
    /// When the run was stored.
    #[schema(format = DateTime)]
    recorded_at: String,
    bucket: BucketName,
}

impl From<ClassifiedAnswer> for Evidence {
    fn from(answer: ClassifiedAnswer) -> Self {
        Self {
            run_id: answer.run.0,
            answer_index: answer.position,
            coverage_index: answer.coverage_position,
            citation_index: answer.competing_position,
            citation_host: answer.competing_host,
            engine: answer.engine,
            provider_id: answer.provider,
            recorded_at: postgres_time(answer.recorded_at),
            bucket: answer.bucket.into(),
        }
    }
}

/// A question, or a question and an engine, with how many answers it has.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct GroupView {
    /// Asks for this group alone.
    #[schema(pattern = "^[a-f0-9]{64}$")]
    key: String,
    question: String,
    /// The engine, when the report groups by it.
    #[schema(required = true)]
    engine: Option<String>,
    /// How many answers it holds.
    samples: u64,
    /// The asked part of them, the newest first.
    evidence: Vec<Evidence>,
}

impl From<Group> for GroupView {
    fn from(group: Group) -> Self {
        Self {
            key: group.key,
            question: group.question,
            engine: group.engine,
            samples: group.samples,
            evidence: group.evidence.into_iter().map(Evidence::from).collect(),
        }
    }
}

/// The coverage of a project since its first answer, and a page of the groups of a report.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectReport {
    project_id: Uuid,
    definition: Definition,
    coverage: Coverage,
    /// How many groups there are.
    total_groups: u64,
    limit: u64,
    offset: u64,
    evidence_limit: u64,
    evidence_offset: u64,
    groups: Vec<GroupView>,
}

impl ProjectReport {
    pub(crate) fn of(
        project: Uuid,
        definition: Definition,
        pages: (Page, Page),
        report: Report,
    ) -> Self {
        let (groups, evidence) = pages;
        Self {
            project_id: project,
            definition,
            coverage: Coverage::of(&report.coverage),
            total_groups: report.total_groups,
            limit: groups.limit,
            offset: groups.offset,
            evidence_limit: evidence.limit,
            evidence_offset: evidence.offset,
            groups: report.groups.into_iter().map(GroupView::from).collect(),
        }
    }
}
