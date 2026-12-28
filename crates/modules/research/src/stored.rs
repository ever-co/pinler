// SPDX-License-Identifier: Apache-2.0
//! What other modules read of the stored research, `research.data@1`. Nobody else asks the tables of this module.
//!
//! What is counted comes from the rows of the figures. A run that completed under older rules gets its rows when it is
//! first asked for here, as the overview does it.

mod audits;
mod copies;
mod pages;
mod questions;
mod ranks;
pub(crate) mod runs;
mod sites;
#[cfg(test)]
pub(crate) mod tests;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{Project, ProjectId};
use ever_pinler_research_data_api::{
    AnswerScope, AnswersAfterAsked, AnswersPage, AuditEvidence, AuditEvidenceAsked, AuditHeader,
    AuditHeadersAsked, AuditPage, AuditPageAsked, BucketCount, CitedPageAsked, CitedPages,
    CitedPagesAsked, CitedSite, ClassifiedAnswer, ClassifiedAsked, CompletedRunsAsked,
    ProjectRanks, RankSpansAsked, ResearchData, Run, RunAsked, SiteReadings, SiteReadingsAsked,
    is_page_id, run_not_found,
};

use crate::figures::{self, Of};
use crate::service::{Done, Opened, answered, open};

pub(crate) struct StoredResearch(pub(crate) ModuleContext);

impl StoredResearch {
    async fn open(&self, call: &Call, project: ProjectId) -> Done<Opened> {
        open(&self.0, call, project).await
    }

    /// The same, with the rows of every completed run made.
    async fn open_counted(&self, call: &Call, project: ProjectId) -> Done<Opened> {
        let opened = self.open(call, project).await?;
        self.count(&opened.txn, &opened.project).await?;
        Ok(opened)
    }

    async fn txn(&self, scope: &TenantScope) -> Done<TenantTxn> {
        Ok(self.0.txn(scope).await?)
    }

    async fn count(&self, txn: &TenantTxn, project: &Project) -> Done<()> {
        let of = Of {
            project: project.id.0,
            domain: &project.domain,
        };
        figures::catch_up(&self.0, txn, of).await?;
        Ok(())
    }

    async fn cited_sites(&self, call: &Call, project: ProjectId) -> Done<Vec<CitedSite>> {
        let opened = self.open_counted(call, project).await?;
        let sites = sites::cited(&opened.txn, project.0, self.0.now()).await?;
        opened.close().await?;
        Ok(sites)
    }

    async fn site_readings(
        &self,
        call: &Call,
        asked: SiteReadingsAsked,
    ) -> Done<Vec<SiteReadings>> {
        let opened = self.open(call, asked.project).await?;
        let readings = sites::readings(&opened.txn, &asked).await?;
        opened.close().await?;
        Ok(readings)
    }

    async fn cited_pages(&self, call: &Call, asked: CitedPagesAsked) -> Done<CitedPages> {
        asked.check()??;
        let opened = self.open_counted(call, asked.project).await?;
        let pages = match &asked.page_id {
            Some(id) => pages::one(&opened.txn, &asked, id).await?,
            None => pages::listed(&opened.txn, &asked, self.0.now()).await?,
        };
        opened.close().await?;
        Ok(pages)
    }

    async fn cited_page(&self, call: &Call, asked: CitedPageAsked) -> Done<Option<String>> {
        let opened = self.open_counted(call, asked.project).await?;
        let mut address = None;
        if is_page_id(&asked.page_id) {
            address = pages::address(&opened.txn, &asked).await?;
        }
        opened.close().await?;
        Ok(address)
    }

    async fn completed_runs(&self, call: &Call, asked: CompletedRunsAsked) -> Done<Vec<Run>> {
        asked.check()?;
        let opened = self.open(call, asked.project).await?;
        let found = runs::completed(&opened.txn, &asked).await?;
        opened.close().await?;
        let found = found.into_iter().map(runs::view);
        Ok(found.collect::<Answer<_>>()?)
    }

    async fn run(&self, call: &Call, asked: RunAsked) -> Done<Run> {
        let opened = self.open(call, asked.project).await?;
        let found = crate::runs::find(&opened.txn, asked.project.0, asked.run.0).await?;
        opened.close().await?;
        Ok(runs::view(found.ok_or_else(run_not_found)?)?)
    }

    async fn audit_headers(&self, call: &Call, asked: AuditHeadersAsked) -> Done<Vec<AuditHeader>> {
        asked.days.check()?;
        let opened = self.open(call, asked.project).await?;
        let headers = audits::headers(&opened.txn, &asked).await?;
        opened.close().await?;
        Ok(headers)
    }

    async fn audit_page(&self, call: &Call, asked: AuditPageAsked) -> Done<AuditPage> {
        asked.check()??;
        let opened = self.open(call, asked.project).await?;
        let page = audits::page(&opened.txn, &asked).await?;
        opened.close().await?;
        Ok(page)
    }

    async fn audit_evidence(
        &self,
        call: &Call,
        asked: AuditEvidenceAsked,
    ) -> Done<Vec<AuditEvidence>> {
        asked.check()?;
        let opened = self.open(call, asked.project).await?;
        let audits = audits::with_ids(&opened.txn, &asked).await?;
        opened.close().await?;
        Ok(audits)
    }

    async fn answers_after(&self, call: &Call, asked: AnswersAfterAsked) -> Done<AnswersPage> {
        let limit = asked.checked_limit()?;
        let opened = self.open_counted(call, asked.project).await?;
        let after = copies::after(&opened.txn, &opened.project, asked.cursor.as_deref(), limit);
        let page = after.await?;
        opened.close().await?;
        Ok(page)
    }
}

#[async_trait]
impl ResearchData for StoredResearch {
    async fn cited_sites(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<Vec<CitedSite>, Problem>> {
        answered(self.cited_sites(call, project).await)
    }

    async fn site_readings(
        &self,
        call: &Call,
        asked: SiteReadingsAsked,
    ) -> Answer<Result<Vec<SiteReadings>, Problem>> {
        answered(self.site_readings(call, asked).await)
    }

    async fn classified_answers(
        &self,
        call: &Call,
        asked: ClassifiedAsked,
    ) -> Answer<Vec<ClassifiedAnswer>> {
        questions::classified(self, call, asked).await
    }

    async fn bucket_counts(
        &self,
        call: &Call,
        scopes: Vec<AnswerScope>,
    ) -> Answer<Vec<BucketCount>> {
        questions::counts(self, call, scopes).await
    }

    async fn cited_pages(
        &self,
        call: &Call,
        asked: CitedPagesAsked,
    ) -> Answer<Result<CitedPages, Problem>> {
        answered(self.cited_pages(call, asked).await)
    }

    async fn cited_page(
        &self,
        call: &Call,
        asked: CitedPageAsked,
    ) -> Answer<Result<Option<String>, Problem>> {
        answered(self.cited_page(call, asked).await)
    }

    async fn completed_runs(
        &self,
        call: &Call,
        asked: CompletedRunsAsked,
    ) -> Answer<Result<Vec<Run>, Problem>> {
        answered(self.completed_runs(call, asked).await)
    }

    async fn run(&self, call: &Call, asked: RunAsked) -> Answer<Result<Run, Problem>> {
        answered(self.run(call, asked).await)
    }

    async fn audit_headers(
        &self,
        call: &Call,
        asked: AuditHeadersAsked,
    ) -> Answer<Result<Vec<AuditHeader>, Problem>> {
        answered(self.audit_headers(call, asked).await)
    }

    async fn audit_page(
        &self,
        call: &Call,
        asked: AuditPageAsked,
    ) -> Answer<Result<AuditPage, Problem>> {
        answered(self.audit_page(call, asked).await)
    }

    async fn audit_evidence(
        &self,
        call: &Call,
        asked: AuditEvidenceAsked,
    ) -> Answer<Result<Vec<AuditEvidence>, Problem>> {
        answered(self.audit_evidence(call, asked).await)
    }

    async fn answers_after(
        &self,
        call: &Call,
        asked: AnswersAfterAsked,
    ) -> Answer<Result<AnswersPage, Problem>> {
        answered(self.answers_after(call, asked).await)
    }

    async fn rank_spans(&self, call: &Call, asked: RankSpansAsked) -> Answer<Vec<ProjectRanks>> {
        let ranks = ranks::over_spans(self, call, asked).await;
        ranks.map_err(questions::failed)
    }
}
