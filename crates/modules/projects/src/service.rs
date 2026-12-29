// SPDX-License-Identifier: Apache-2.0
//! The projects of a workspace, for the operations of this module and for other modules.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{DbErr, TenantTxn, unanswered, unknown_if_kept};
use ever_pinler_http::ApiResult;
use ever_pinler_identity_api::Visitors;
use ever_pinler_local_time::Zone;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{
    Hold, HoldProject, NewProject, Project, ProjectId, ProjectPage, Projects, TimeZone,
    check_count, project_name, project_not_found,
};

use crate::store;

pub(crate) struct ProjectsService(pub(crate) ModuleContext);

impl ProjectsService {
    async fn begin(&self, call: &Call) -> Answer<TenantTxn> {
        self.0.txn(&call.scope()?).await.map_err(unanswered)
    }

    /// Takes the place of one project in the workspace of a visitor. Everybody else has as many as they like.
    async fn take_place(&self, call: &Call, txn: &TenantTxn) -> Answer<Result<Nothing, Problem>> {
        let is_visitor = |kind| kind == WorkspaceKind::Visitor;
        if !call.workspace.is_some_and(|one| is_visitor(one.kind)) {
            return Ok(Ok(Nothing {}));
        }
        let visitors = self.0.service::<dyn Visitors>(txn.scope()).await;
        let visitors = visitors.map_err(|why| CallError::retry("visitors", why.to_string()))?;
        visitors.take_project(call, txn, Nothing {}).await
    }

    /// Keeps the time zone somebody chose, under the name it has today, or takes the choice back. The second one is what
    /// the project went by until now.
    pub(crate) async fn choose_time_zone(
        &self,
        scope: &TenantScope,
        id: ProjectId,
        name: Option<String>,
    ) -> ApiResult<(TimeZone, TimeZone)> {
        let name = match name {
            Some(name) => Some(known_time_zone(&name)?),
            None => None,
        };
        let txn = self.0.txn(scope).await?;
        // Of two people who choose at once, each hears what the other one chose.
        store::hold_alone(&txn, id).await?;
        let before = store::time_zone(&txn, id).await?;
        let before = before.ok_or_else(project_not_found)?;
        store::set_time_zone(&txn, id, name.clone()).await?;
        txn.commit().await?;
        Ok((name.into(), before.into()))
    }

    /// Gives a project another name. The answer is its name now, and the one before.
    pub(crate) async fn rename(
        &self,
        scope: &TenantScope,
        id: ProjectId,
        name: &str,
    ) -> ApiResult<(String, String)> {
        let name = project_name(name)?;
        let txn = self.0.txn(scope).await?;
        // Of two people who rename at once, each hears what the other one wrote.
        let before = store::hold_alone(&txn, id).await?;
        let before = before.ok_or_else(project_not_found)?;
        store::set_name(&txn, id, &name).await?;
        txn.commit().await?;
        Ok((name, before.name))
    }

    /// The projects of one workspace among these, for a question that spans several.
    async fn of_workspace(
        &self,
        workspace: WorkspaceId,
        ids: &[ProjectId],
    ) -> Result<Vec<Project>, DbErr> {
        let scope = TenantScope::for_workspace(workspace);
        store::find_all(&self.0.txn(&scope).await?, ids).await
    }

    async fn of_any_workspace(
        &self,
        ids: &[ProjectId],
    ) -> Result<BTreeMap<ProjectId, Project>, DbErr> {
        let txn = self.0.db().plain_txn().await?;
        let lines = store::workspaces_of(&txn, ids).await?;
        txn.commit().await?;
        let mut by_workspace: BTreeMap<WorkspaceId, Vec<ProjectId>> = BTreeMap::new();
        for (id, workspace) in lines {
            by_workspace.entry(workspace).or_default().push(id);
        }
        let mut found = BTreeMap::new();
        for (workspace, ids) in by_workspace {
            let projects = self.of_workspace(workspace, &ids).await?;
            found.extend(projects.into_iter().map(|project| (project.id, project)));
        }
        Ok(found)
    }
}

/// The name of today of a time zone, or the refusal for one nobody knows.
fn known_time_zone(name: &str) -> Result<String, Problem> {
    let zone = Zone::named(name).ok_or_else(|| {
        let message = "must be a time zone, such as Europe/Berlin".to_owned();
        let path = "timeZone".to_owned();
        Problem::invalid("Check the time zone.", vec![FieldProblem { path, message }])
    })?;
    Ok(zone.name().to_owned())
}

#[async_trait]
impl Projects for ProjectsService {
    async fn find(&self, call: &Call, id: ProjectId) -> Answer<Result<Project, Problem>> {
        let txn = self.begin(call).await?;
        let found = store::find(&txn, id).await.map_err(unanswered)?;
        Ok(found.ok_or_else(project_not_found))
    }

    async fn find_in_any_workspace(&self, _: &Call, ids: Vec<ProjectId>) -> Answer<Vec<Project>> {
        check_count(&ids)?;
        let mut found = self.of_any_workspace(&ids).await.map_err(unanswered)?;
        let mut seen = BTreeSet::new();
        let each_once = ids.into_iter().filter(|id| seen.insert(*id));
        Ok(each_once.filter_map(|id| found.remove(&id)).collect())
    }

    async fn workspace_of(&self, _: &Call, id: ProjectId) -> Answer<Option<WorkspaceId>> {
        let txn = self.0.db().plain_txn().await.map_err(unanswered)?;
        let lines = store::workspaces_of(&txn, &[id]).await;
        let lines = lines.map_err(unanswered)?;
        Ok(lines.first().map(|(_, workspace)| *workspace))
    }

    async fn hold(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        held: HoldProject,
    ) -> Answer<Result<Project, Problem>> {
        let txn = TenantTxn::of_caller(transaction).map_err(unanswered)?;
        if txn.scope() != &call.scope()? {
            let log = "the transaction is for another workspace than the call";
            return Err(CallError::permanent("other_workspace", log));
        }
        let found = match held.hold {
            Hold::Shared => store::hold_shared(txn, held.id).await,
            Hold::Alone => store::hold_alone(txn, held.id).await,
        };
        let found = found.map_err(unanswered)?;
        Ok(found.ok_or_else(project_not_found))
    }

    async fn create(&self, call: &Call, project: NewProject) -> Answer<Result<Project, Problem>> {
        let details = match project.check() {
            Ok(details) => details,
            Err(problem) => return Ok(Err(problem)),
        };
        let txn = self.begin(call).await?;
        if let Err(refusal) = self.take_place(call, &txn).await? {
            return Ok(Err(refusal));
        }
        let id = ProjectId::new(self.0.ids());
        let added = store::add(&txn, id, details, self.0.now()).await;
        let added = added.map_err(unanswered)?;
        txn.commit().await.map_err(unknown_if_kept)?;
        Ok(Ok(added))
    }

    async fn list(&self, call: &Call, page: ProjectPage) -> Answer<Vec<Project>> {
        page.check()?;
        let txn = self.begin(call).await?;
        store::list(&txn, page).await.map_err(unanswered)
    }

    async fn time_zone(&self, call: &Call, id: ProjectId) -> Answer<Result<TimeZone, Problem>> {
        let txn = self.begin(call).await?;
        let found = store::time_zone(&txn, id).await.map_err(unanswered)?;
        Ok(found.map(TimeZone::from).ok_or_else(project_not_found))
    }

    async fn count(&self, call: &Call, _: Nothing) -> Answer<u64> {
        let txn = self.begin(call).await?;
        store::count(&txn).await.map_err(unanswered)
    }
}
