// SPDX-License-Identifier: Apache-2.0
//! What an agency report shows: how the answers of its sources fall in the eight buckets, each source by its label. No
//! address, question, answer, project or workspace is in it.

use std::collections::BTreeMap;

use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_research_data_api::{AnswerScope, Bucket, ResearchData};
use serde::Serialize;
use utoipa::ToSchema;

use super::tables::approval::{self, Dataset};
use crate::reading::Page;
use crate::views::Coverage;

/// The form of the summary.
const VERSION: u32 = 1;

/// The counts of an agency report.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AgencyCoverage {
    /// The form of this summary.
    #[schema(minimum = 1, maximum = 1)]
    version: u32,
    #[schema(min_length = 1, max_length = 100)]
    title: String,
    dataset: Dataset,
    /// How many sources the counts are of.
    #[schema(minimum = 0)]
    total_sources: u64,
    #[schema(minimum = 0)]
    limit: u64,
    #[schema(minimum = 0)]
    offset: u64,
    /// The counts of all the sources, also of those on other pages.
    coverage: Coverage,
    sources: Vec<AgencySourceCoverage>,
}

/// The counts of one source of an agency report.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AgencySourceCoverage {
    /// The name its project chose for the report.
    #[schema(min_length = 1, max_length = 80)]
    label: String,
    coverage: Coverage,
}

/// A source of a report: the approval, and the answers it opens.
pub(crate) struct Source {
    pub(crate) approval: approval::Model,
    answers: AnswerScope,
}

/// The sources whose project still belongs to the workspace that approved it. An approval of a project that went to
/// another workspace opens nothing.
pub(crate) async fn sources(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    approvals: Vec<approval::Model>,
) -> Answer<Vec<Source>> {
    if approvals.is_empty() {
        return Ok(Vec::new());
    }
    let projects = cx.service::<dyn Projects>(scope).await;
    let projects = projects.map_err(|why| CallError::retry("projects", why.to_string()))?;
    let ids = approvals.iter().map(|one| ProjectId(one.project_id));
    let found = projects.find_in_any_workspace(call, ids.collect()).await?;
    let found: BTreeMap<_, _> = found.iter().map(|one| (one.id.uuid(), one)).collect();
    let sources = approvals.into_iter().filter_map(|approval| {
        let project = found.get(&approval.project_id)?;
        let is_owned = project.workspace_id.uuid() == approval.workspace_id;
        is_owned.then(|| Source {
            approval,
            answers: AnswerScope {
                project: project.id,
                domain: project.domain.to_ascii_lowercase(),
            },
        })
    });
    Ok(sources.collect())
}

/// The counts of these sources, and a page of them by label.
pub(crate) async fn coverage(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    title: String,
    mut sources: Vec<Source>,
    page: Page,
) -> Answer<AgencyCoverage> {
    let by_source = counts(cx, scope, call, &sources).await?;
    let mut all = BTreeMap::new();
    for counts in by_source.values() {
        for (bucket, count) in counts {
            *all.entry(*bucket).or_default() += count;
        }
    }
    let total_sources = u64::try_from(sources.len()).unwrap_or(u64::MAX);
    sources.sort_by(|one, other| {
        let place = |source: &Source| (source.approval.label.clone(), source.approval.id);
        place(one).cmp(&place(other))
    });
    let nothing = BTreeMap::new();
    let shown = page.of(sources).into_iter().map(|source| {
        let counts = by_source.get(&source.answers.project).unwrap_or(&nothing);
        AgencySourceCoverage {
            label: source.approval.label,
            coverage: Coverage::of(counts),
        }
    });
    Ok(AgencyCoverage {
        version: VERSION,
        title,
        dataset: Dataset::AnswerCitationEvidence,
        total_sources,
        limit: page.limit,
        offset: page.offset,
        coverage: Coverage::of(&all),
        sources: shown.collect(),
    })
}

/// How the answers of each source fall in the buckets, asked in one call for all of them.
async fn counts(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    sources: &[Source],
) -> Answer<BTreeMap<ProjectId, BTreeMap<Bucket, u64>>> {
    let mut by_source: BTreeMap<ProjectId, BTreeMap<Bucket, u64>> = BTreeMap::new();
    if sources.is_empty() {
        return Ok(by_source);
    }
    let research = cx.service::<dyn ResearchData>(scope).await;
    let research = research.map_err(|why| CallError::retry("research data", why.to_string()))?;
    let asked = sources.iter().map(|source| source.answers.clone());
    for count in research.bucket_counts(call, asked.collect()).await? {
        let counts = by_source.entry(count.project).or_default();
        counts.insert(count.bucket, count.count);
    }
    Ok(by_source)
}
