// SPDX-License-Identifier: Apache-2.0
//! `visibility` in memory: a test says what each project holds.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use time::Duration;

use crate::{
    CitedPage, CitedPagesAsked, CitingPage, CitingPagesAsked, Figures, FiguresAsked, PageOwner,
    Visibility, VisibilityPrompt, check_days, project_not_found,
};

/// What one project holds.
#[derive(Debug, Clone)]
struct Held {
    figures: Figures,
    citing: Vec<CitingPage>,
    cited: Vec<CitedPage>,
    prompts: Vec<VisibilityPrompt>,
}

/// The service without a database. A copy shares the same projects.
#[derive(Debug, Clone, Default)]
pub struct FakeVisibility {
    projects: Arc<Mutex<BTreeMap<(WorkspaceId, ProjectId), Held>>>,
}

impl FakeVisibility {
    /// A project of this workspace with these figures and nothing else.
    pub fn add(&self, workspace: WorkspaceId, project: ProjectId, figures: Figures) {
        let held = Held {
            figures,
            citing: Vec::new(),
            cited: Vec::new(),
            prompts: Vec::new(),
        };
        self.held().insert((workspace, project), held);
    }

    /// A page cited beside competitors, for a project added before.
    pub fn add_citing(&self, workspace: WorkspaceId, project: ProjectId, page: CitingPage) {
        if let Some(held) = self.held().get_mut(&(workspace, project)) {
            held.citing.push(page);
        }
    }

    /// A cited page, for a project added before.
    pub fn add_cited(&self, workspace: WorkspaceId, project: ProjectId, page: CitedPage) {
        if let Some(held) = self.held().get_mut(&(workspace, project)) {
            held.cited.push(page);
        }
    }

    /// A prompt, for a project added before.
    pub fn add_prompt(&self, workspace: WorkspaceId, project: ProjectId, prompt: VisibilityPrompt) {
        if let Some(held) = self.held().get_mut(&(workspace, project)) {
            held.prompts.push(prompt);
        }
    }

    fn held(&self) -> MutexGuard<'_, BTreeMap<(WorkspaceId, ProjectId), Held>> {
        self.projects.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of(&self, call: &Call, project: ProjectId) -> Result<Held, Problem> {
        let workspace = call.workspace.as_ref().map(|one| one.id);
        let workspace = workspace.ok_or_else(project_not_found)?;
        let held = self.held();
        held.get(&(workspace, project))
            .cloned()
            .ok_or_else(project_not_found)
    }
}

#[async_trait]
impl Visibility for FakeVisibility {
    async fn figures(&self, call: &Call, asked: FiguresAsked) -> Answer<Result<Figures, Problem>> {
        if let Err(problem) = asked.filter.check() {
            return Ok(Err(problem));
        }
        Ok(self.of(call, asked.project).map(|held| held.figures))
    }

    async fn citing_pages(
        &self,
        call: &Call,
        asked: CitingPagesAsked,
    ) -> Answer<Result<Vec<CitingPage>, Problem>> {
        if let Err(problem) = check_days(asked.days) {
            return Ok(Err(problem));
        }
        let held = match self.of(call, asked.project) {
            Ok(held) => held,
            Err(problem) => return Ok(Err(problem)),
        };
        let since = call.deadline - Duration::days(i64::from(asked.days));
        let mut pages: Vec<CitingPage> = held
            .citing
            .into_iter()
            .filter(|page| page.cited_at >= since)
            .filter(|page| {
                asked
                    .competitor
                    .is_none_or(|one| page.competitors.contains(&one))
            })
            .collect();
        pages.sort_by_key(|page| std::cmp::Reverse(page.cited_at));
        Ok(Ok(pages))
    }

    async fn cited_pages(
        &self,
        call: &Call,
        asked: CitedPagesAsked,
    ) -> Answer<Result<Vec<CitedPage>, Problem>> {
        if let Err(problem) = check_days(asked.days) {
            return Ok(Err(problem));
        }
        let held = match self.of(call, asked.project) {
            Ok(held) => held,
            Err(problem) => return Ok(Err(problem)),
        };
        let mut pages = held.cited;
        pages.sort_by(|one, other| {
            let brand_first = |page: &CitedPage| page.owner != PageOwner::Brand;
            (brand_first(one), other.citations).cmp(&(brand_first(other), one.citations))
        });
        Ok(Ok(pages))
    }

    async fn prompts(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<Vec<VisibilityPrompt>, Problem>> {
        Ok(self.of(call, project).map(|held| held.prompts))
    }
}
