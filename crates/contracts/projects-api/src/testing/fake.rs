// SPDX-License-Identifier: Apache-2.0
//! `projects` in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_identity_api::Visitors;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW};

use crate::{
    HoldProject, NewProject, Project, ProjectId, ProjectPage, Projects, TimeZone, check_count,
    project_not_found,
};

/// The service of `projects` without a database. A copy shares the same projects.
#[derive(Clone)]
pub struct FakeProjects {
    visitors: Arc<dyn Visitors>,
    projects: Arc<Mutex<BTreeMap<ProjectId, Project>>>,
    zones: Arc<Mutex<BTreeMap<ProjectId, String>>>,
}

impl FakeProjects {
    /// No project yet. `visitors` says whether a visitor may make one more.
    #[must_use]
    pub fn new(visitors: Arc<dyn Visitors>) -> Self {
        Self {
            visitors,
            projects: Arc::default(),
            zones: Arc::default(),
        }
    }

    /// Adds a project as it is, or changes the one with this id, without asking anybody.
    pub fn add(&self, project: Project) {
        self.projects().insert(project.id, project);
    }

    /// Chooses the time zone of a project, without a look at the list of names, or takes the choice back.
    pub fn choose_time_zone(&self, id: ProjectId, name: Option<&str>) {
        let mut zones = self.zones();
        match name {
            Some(name) => zones.insert(id, name.to_owned()),
            None => zones.remove(&id),
        };
    }

    fn zones(&self) -> MutexGuard<'_, BTreeMap<ProjectId, String>> {
        self.zones.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn projects(&self) -> MutexGuard<'_, BTreeMap<ProjectId, Project>> {
        self.projects.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of_workspace(&self, workspace: WorkspaceId, id: ProjectId) -> Result<Project, Problem> {
        let projects = self.projects();
        let found = projects.get(&id);
        let found = found.filter(|project| project.workspace_id == workspace);
        found.cloned().ok_or_else(project_not_found)
    }

    /// Every project of a workspace, the newest first.
    fn newest_first(&self, workspace: WorkspaceId) -> Vec<Project> {
        let projects = self.projects();
        let own = projects.values();
        let own = own.filter(|project| project.workspace_id == workspace);
        let mut own: Vec<Project> = own.cloned().collect();
        own.sort_by_key(|project| std::cmp::Reverse((project.created_at, project.id)));
        own
    }
}

/// For a test where nobody is a visitor.
impl Default for FakeProjects {
    fn default() -> Self {
        Self::new(Arc::new(FakeIdentity::new()))
    }
}

impl std::fmt::Debug for FakeProjects {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "FakeProjects({})", self.projects().len())
    }
}

#[async_trait]
impl Projects for FakeProjects {
    async fn find(&self, call: &Call, id: ProjectId) -> Answer<Result<Project, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.of_workspace(workspace, id))
    }

    async fn find_in_any_workspace(&self, _: &Call, ids: Vec<ProjectId>) -> Answer<Vec<Project>> {
        check_count(&ids)?;
        let projects = self.projects();
        let mut seen = BTreeSet::new();
        let each_once = ids.into_iter().filter(|id| seen.insert(*id));
        let found = each_once.filter_map(|id| projects.get(&id).cloned());
        Ok(found.collect())
    }

    async fn workspace_of(&self, _: &Call, id: ProjectId) -> Answer<Option<WorkspaceId>> {
        Ok(self.projects().get(&id).map(|project| project.workspace_id))
    }

    /// Answers at once. Nothing waits in memory.
    async fn hold(
        &self,
        call: &Call,
        _: &dyn Transaction,
        held: HoldProject,
    ) -> Answer<Result<Project, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.of_workspace(workspace, held.id))
    }

    async fn create(&self, call: &Call, project: NewProject) -> Answer<Result<Project, Problem>> {
        let workspace_id = call.scope()?.workspace();
        let details = match project.check() {
            Ok(details) => details,
            Err(problem) => return Ok(Err(problem)),
        };
        let transaction = FakeTransaction::begin();
        let place = self.visitors.take_project(call, &transaction, Nothing {});
        if let Err(refusal) = place.await? {
            return Ok(Err(refusal));
        }
        transaction.keep();
        let mut projects = self.projects();
        let project = Project {
            id: ProjectId(CountedIds::nth(0x9A0_0000 + projects.len() as u64)),
            workspace_id,
            name: details.name,
            domain: details.domain,
            market: details.market,
            language: details.language,
            created_at: TEST_NOW,
        };
        projects.insert(project.id, project.clone());
        Ok(Ok(project))
    }

    async fn list(&self, call: &Call, page: ProjectPage) -> Answer<Vec<Project>> {
        let workspace = call.scope()?.workspace();
        page.check()?;
        let own = self.newest_first(workspace).into_iter();
        let skipped = usize::try_from(page.offset).unwrap_or(usize::MAX);
        let taken = usize::try_from(page.limit).unwrap_or(usize::MAX);
        Ok(own.skip(skipped).take(taken).collect())
    }

    async fn time_zone(&self, call: &Call, id: ProjectId) -> Answer<Result<TimeZone, Problem>> {
        let workspace = call.scope()?.workspace();
        let found = self.of_workspace(workspace, id);
        let zone = |project: Project| self.zones().get(&project.id).cloned().into();
        Ok(found.map(zone))
    }

    async fn count(&self, call: &Call, _: Nothing) -> Answer<u64> {
        let workspace = call.scope()?.workspace();
        Ok(self.newest_first(workspace).len() as u64)
    }
}
