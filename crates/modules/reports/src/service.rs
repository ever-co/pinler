// SPDX-License-Identifier: Apache-2.0
//! The topic gaps of a project, for other modules such as the chat.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::problem::Problem;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_reports_api::{ReportEvidence, ReportGroup, Reports, TopicGaps, TopicGapsAsked};

use crate::definitions::topic_gaps;
use crate::reading::{Asked, Group, Page};
use crate::source;

pub(crate) struct ReportsService(pub(crate) ModuleContext);

#[async_trait]
impl Reports for ReportsService {
    async fn topic_gaps(
        &self,
        call: &Call,
        asked: TopicGapsAsked,
    ) -> Answer<Result<TopicGaps, Problem>> {
        asked.check()?;
        let scope = call.scope()?;
        let project = match source::project(&self.0, &scope, call, asked.project).await? {
            Ok(project) => project,
            Err(problem) => return Ok(Err(problem)),
        };
        let first = |limit: u32| Page {
            limit: limit.into(),
            offset: 0,
        };
        let pages = Asked {
            groups: first(asked.groups),
            evidence: first(asked.evidence),
            only: None,
        };
        let read = source::read(&self.0, &scope, call, &topic_gaps(), project, pages).await?;
        Ok(Ok(TopicGaps {
            coverage: read.coverage,
            total_groups: read.total_groups,
            groups: read.groups.into_iter().map(group).collect(),
        }))
    }
}

fn group(group: Group) -> ReportGroup {
    let evidence = group.evidence.into_iter().map(|answer| ReportEvidence {
        run: answer.run,
        position: answer.position,
        provider: answer.provider,
        engine: answer.engine,
        recorded_at: answer.recorded_at,
        bucket: answer.bucket,
        coverage_position: answer.coverage_position,
        citation_position: answer.competing_position,
        citation_host: answer.competing_host,
    });
    ReportGroup {
        key: group.key,
        question: group.question,
        engine: group.engine,
        samples: group.samples,
        evidence: evidence.collect(),
    }
}
