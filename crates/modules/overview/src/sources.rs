// SPDX-License-Identifier: Apache-2.0
//! What the modules that measure answer. One that is not installed, off, not set up, or that fails has no answer, and
//! that is no error of the overview: the log says why, and its figures stay empty.

use std::collections::HashMap;
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, Contract};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::span::Span;
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{RankCounts, RankSpansAsked, ResearchData};
use ever_pinler_site_data_api::figures::{
    DayRange, SearchMeasures, SearchSpansAsked, SiteDataFigures,
};
use ever_pinler_visibility_api::{
    AnswersNaming, NamedCompanies, NamedCompaniesAsked, NamedInAnswers, NamedSpansAsked,
};

/// The figures of some projects, one for each span asked about. A project without any is not in it.
#[derive(Debug, Clone)]
pub(crate) struct Spans<T>(HashMap<ProjectId, Vec<Option<T>>>);

impl<T: Copy> Spans<T> {
    /// What was measured in the span at this place.
    pub(crate) fn at(&self, project: ProjectId, place: usize) -> Option<T> {
        self.0.get(&project)?.get(place).copied().flatten()
    }

    /// Of what a module answered, or of no answer.
    fn of(answered: Option<impl IntoIterator<Item = (ProjectId, Vec<Option<T>>)>>) -> Self {
        Self(answered.into_iter().flatten().collect())
    }
}

/// The modules that measure, for one request.
pub(crate) struct Sources<'a> {
    pub(crate) cx: &'a ModuleContext,
    pub(crate) scope: &'a TenantScope,
    pub(crate) call: &'a Call,
}

impl Sources<'_> {
    /// Search of these projects over spans of days that follow each other.
    pub(crate) async fn search(
        &self,
        projects: &[ProjectId],
        spans: Vec<DayRange>,
    ) -> Spans<SearchMeasures> {
        let asked = SearchSpansAsked {
            projects: projects.to_vec(),
            spans,
        };
        let answered = match self.part::<dyn SiteDataFigures>().await {
            Some(part) => said::<dyn SiteDataFigures, _>(part.search_spans(self.call, asked).await),
            None => None,
        };
        let found = answered.and_then(|answer| match answer {
            Ok(found) => Some(found),
            Err(refused) => {
                tracing::warn!(refused = %refused.message, "search data refused the overview");
                None
            }
        });
        Spans::of(found.map(|found| found.into_iter().map(|one| (one.project, one.spans))))
    }

    /// The answers of these projects over spans of time that follow each other, and how many name each one's brand.
    pub(crate) async fn answers(
        &self,
        projects: &[ProjectId],
        spans: Vec<Span>,
    ) -> Spans<AnswersNaming> {
        let asked = NamedSpansAsked {
            projects: projects.to_vec(),
            spans,
        };
        let found = match self.part::<dyn NamedInAnswers>().await {
            Some(part) => said::<dyn NamedInAnswers, _>(part.named_spans(self.call, asked).await),
            None => None,
        };
        Spans::of(found.map(|found| found.into_iter().map(|one| (one.project, one.spans))))
    }

    /// The companies the answers of a project name.
    pub(crate) async fn companies(&self, project: ProjectId, span: Span) -> Option<NamedCompanies> {
        let asked = NamedCompaniesAsked { project, span };
        let part = self.part::<dyn NamedInAnswers>().await?;
        said::<dyn NamedInAnswers, _>(part.named_companies(self.call, asked).await)
    }

    /// Where the tracked keywords of these projects stood over spans of time that follow each other.
    pub(crate) async fn ranks(
        &self,
        projects: &[ProjectId],
        spans: Vec<Span>,
    ) -> Spans<RankCounts> {
        let asked = RankSpansAsked {
            projects: projects.to_vec(),
            spans,
        };
        let found = match self.part::<dyn ResearchData>().await {
            Some(part) => said::<dyn ResearchData, _>(part.rank_spans(self.call, asked).await),
            None => None,
        };
        Spans::of(found.map(|found| found.into_iter().map(|one| (one.project, one.spans))))
    }

    /// A module that measures, where it is there, on and set up.
    async fn part<C: Contract + ?Sized>(&self) -> Option<Arc<C>> {
        match self.cx.service::<C>(self.scope).await {
            Ok(part) => Some(part),
            Err(Unavailable::Failed(why)) => {
                tracing::warn!(contract = %C::CONTRACT, %why, "a part of the overview could not be reached");
                None
            }
            Err(_) => None,
        }
    }
}

/// What a module answered, or nothing when it failed.
fn said<C: Contract + ?Sized, T>(answer: Answer<T>) -> Option<T> {
    match answer {
        Ok(said) => Some(said),
        Err(failed) => {
            tracing::warn!(contract = %C::CONTRACT, code = %failed.code, log = %failed.log, "a part of the overview failed");
            None
        }
    }
}
