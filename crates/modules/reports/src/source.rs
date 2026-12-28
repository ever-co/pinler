// SPDX-License-Identifier: Apache-2.0
//! Where a report comes from: the project, checked by the projects module, and its classified answers and counts, read
//! from the research data.

use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_research_data_api::{AnswerScope, ClassifiedAsked, ResearchData};

use crate::definitions::{self, Definition};
use crate::reading::{Asked, Report, report};

/// The definitions of this installation, in the order they were read.
pub(crate) fn definitions(cx: &ModuleContext) -> Result<Vec<Definition>, Problem> {
    definitions::load(cx.env().get(definitions::SETTING)).map_err(|_| Problem::internal())
}

/// The project, when the caller's workspace has it, as the research data reads it.
pub(crate) async fn project(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    id: ProjectId,
) -> Answer<Result<AnswerScope, Problem>> {
    let projects = cx.service::<dyn Projects>(scope).await;
    let projects = projects.map_err(|why| CallError::retry("projects", why.to_string()))?;
    let found = projects.find(call, id).await?;
    Ok(found.map(|project| AnswerScope {
        project: project.id,
        domain: project.domain.to_ascii_lowercase(),
    }))
}

/// A page of a report of a project the caller may read.
pub(crate) async fn read(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    definition: &Definition,
    project: AnswerScope,
    asked: Asked<'_>,
) -> Answer<Report> {
    let research = cx.service::<dyn ResearchData>(scope).await;
    let research = research.map_err(|why| CallError::retry("research data", why.to_string()))?;
    let classified = ClassifiedAsked {
        scopes: vec![project.clone()],
        buckets: Some(definition.include.clone()),
    };
    let answers = research.classified_answers(call, classified).await?;
    let counts = research.bucket_counts(call, vec![project.clone()]).await?;
    Ok(report(definition, project.project, answers, &counts, asked))
}
