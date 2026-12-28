// SPDX-License-Identifier: Apache-2.0
//! The job of a run. It checks the supplier again, reserves the month's units and claims the run in one transaction,
//! asks the supplier and then the recommendation rules, and keeps what they found with an action for each recommendation.
//! A run that ends either way sends `research.run.finished.v1` in the transaction that stores its end.
//!
//! The supplier has been paid when the rules are asked, so its answer is stored first and no rule can cost it: each one
//! has a thread and a time of its own ([`Apart`]), and a job that ends while they are asked completes its run with the
//! answer as the supplier gave it.
//!
//! A supplier may charge for a call, so an attempt is never repeated: a job that ran past its hour, or whose server
//! stopped, fails its run with the sentence of the old app, and a person checks the supplier's usage before starting
//! another.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_apart::Apart;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::{JobKind, PartId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::{Job, JobEnd, JobError, JobHandler};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_recommendation_rule_api::{RecommendationRules, with_recommendations};
use ever_pinler_research_api::{Finish, RunFinished, RunId};
use ever_pinler_research_provider_api::{Project as Place, ProviderClient, RunRequest, RunResult};
use ever_pinler_usage_api::{LIMIT_REACHED, Reserve, Usage};
use uuid::Uuid;

use crate::actions;
use crate::figures;
use crate::held;
use crate::runs;
use crate::supplier::{Asked, Supplier, place_of};
use crate::tables::run::{self, Status};

/// The kind of the job of a run.
pub(crate) const COLLECT: JobKind = JobKind::from_static("collect");

/// The run took longer than its hour, or its server stopped while the supplier was asked.
pub(crate) const INTERRUPTED: &str =
    "Collection was interrupted. Check supplier usage before starting another run.";
/// The supplier is gone, off, without its account, or lost the operation since the run was started.
pub(crate) const UNAVAILABLE: &str =
    "The research provider is unavailable or does not support this operation.";
/// The supplier failed and has no sentence for a person. Its other words can hold credentials or request payloads, so
/// they stay in the log.
pub(crate) const FAILED: &str =
    "Collection failed. Check the provider configuration, inputs and account limits.";

/// Asks the supplier for one run.
pub(crate) struct Collect {
    /// How long each recommendation rule may take.
    pub(crate) rule_limit: Duration,
}

impl Default for Collect {
    fn default() -> Self {
        Self {
            rule_limit: Duration::from_secs(30),
        }
    }
}

/// A run ready to ask: the supplier built with the workspace's account, and the request.
struct Ready {
    client: ProviderClient,
    request: RunRequest,
    units: u64,
    /// The project, whose own pages are told from others by its domain.
    project: Place,
    /// The rules that add recommendations to what the supplier found, each with the plugin it is of.
    rules: Vec<(PartId, Arc<dyn RecommendationRules>)>,
}

impl Ready {
    /// What the supplier found, with what the recommendation rules add to it. A rule that is wrong is left out and named
    /// in the log.
    async fn judged(&self, call: &Call, found: RunResult) -> RunResult {
        let (parts, rules): (Vec<_>, Vec<_>) = self.rules.iter().cloned().unzip();
        let judged = with_recommendations(call, &rules, &self.project, found).await;
        for one in &judged.left_out {
            tracing::warn!(part = ?parts.get(one.place), code = %one.why.code, why = %one.why.log, "the recommendations of a rule were left out");
        }
        judged.result
    }
}

#[ever_pinler_core::async_trait]
impl JobHandler<ModuleContext> for Collect {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let found = runs::by_id(&txn, id).await?;
        txn.rollback().await?;
        let Some(row) = found.filter(|row| row.status == Status::Queued) else {
            return Ok(());
        };
        let workspace = cx.workspaces().get(scope.workspace()).await?;
        let workspace =
            workspace.ok_or_else(|| JobError::Permanent("no such workspace".to_owned()))?;
        let call = cx.call(&workspace);
        let ready = self.prepare(cx, &scope, &call, &row).await?;
        let txn = cx.txn(&scope).await?;
        let ready = match ready {
            Ok(ready) => ready,
            Err(sentence) => return end_failed(cx, txn, &row, sentence).await,
        };
        if !reserve(cx, &scope, &call, &txn, ready.units).await? {
            return end_failed(cx, txn, &row, LIMIT_REACHED).await;
        }
        if !runs::claim(&txn, id, cx.now()).await? {
            txn.rollback().await?;
            return Ok(());
        }
        txn.commit().await?;
        let answer = ready.client.run(&call, ready.request.clone(), true).await;
        match answer {
            Ok(found) => {
                if !ready.rules.is_empty() {
                    hold(cx, &scope, id, &found).await;
                }
                let result = ready.judged(&call, found).await;
                let txn = cx.txn(&scope).await?;
                end_completed(cx, txn, &row, &ready.project.domain, &result).await
            }
            Err(error) => {
                let txn = cx.txn(&scope).await?;
                let log = format!("the supplier {} failed: {}", row.provider_id, error.log);
                end_failed(cx, txn, &row, error.person.as_deref().unwrap_or(FAILED)).await?;
                Err(JobError::Permanent(log))
            }
        }
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        let sentence = match end {
            JobEnd::PastLimit => INTERRUPTED,
            JobEnd::Failed { .. } | JobEnd::Cancelled => FAILED,
        };
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let row = runs::by_id(&txn, id).await?;
        let answer = held::find(&txn, id).await?;
        txn.rollback().await?;
        let Some(row) = row else { return Ok(()) };
        if let Some(found) = answer
            && let Some(project) = project_of_the_job(cx, &scope, row.project_id).await?
        {
            tracing::warn!(run = %id, ?end, "the run completes with the answer of its supplier, and not every rule was asked");
            let txn = cx.txn(&scope).await?;
            return end_completed(cx, txn, &row, &place_of(&project).domain, &found).await;
        }
        let txn = cx.txn(&scope).await?;
        end_failed(cx, txn, &row, sentence).await
    }
}

/// Stores the answer of a supplier before anybody else sees it. The rules are asked also when it cannot be stored.
async fn hold(cx: &ModuleContext, scope: &TenantScope, run: Uuid, found: &RunResult) {
    let stored = async {
        let txn = cx.txn(scope).await?;
        held::keep(&txn, run, found).await?;
        txn.commit().await
    };
    if let Err(why) = stored.await {
        tracing::warn!(%run, %why, "the answer of a supplier could not be held");
    }
}

/// The project of a run whose job ended.
async fn project_of_the_job(
    cx: &ModuleContext,
    scope: &TenantScope,
    project: Uuid,
) -> Result<Option<Project>, JobError> {
    let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
        return Ok(None);
    };
    project_of(cx, scope, &cx.call(&workspace), project).await
}

impl Collect {
    /// The supplier and the request of a run, or the sentence it fails with. Only a server that cannot answer now makes
    /// the attempt fail; it fails its run with [`FAILED`] when it was the last.
    async fn prepare(
        &self,
        cx: &ModuleContext,
        scope: &TenantScope,
        call: &Call,
        row: &run::Model,
    ) -> Result<Result<Ready, &'static str>, JobError> {
        let project = project_of(cx, scope, call, row.project_id).await?;
        let Some(project) = project else {
            return Ok(Err(UNAVAILABLE));
        };
        let supplier = Supplier::named(cx, scope, &row.provider_id).await?;
        let usable = supplier.filter(|supplier| supplier.refusal(&row.capability).is_none());
        let Some(supplier) = usable else {
            return Ok(Err(UNAVAILABLE));
        };
        let asked = Asked {
            provider: row.provider_id.clone(),
            capability: row.capability.clone(),
            input: row.input.as_object().cloned().unwrap_or_default(),
        };
        let request = asked.request(&project);
        let Ok(plan) = supplier.plan(cx, call, request.clone()).await else {
            return Ok(Err(UNAVAILABLE));
        };
        let client = match supplier.runner(cx, scope).await {
            Ok(client) => client,
            Err(Unavailable::Failed(why)) => return Err(JobError::retry(why)),
            Err(_) => return Ok(Err(UNAVAILABLE)),
        };
        Ok(Ok(Ready {
            client,
            request,
            units: plan.units,
            project: place_of(&project),
            rules: self.rules(cx, scope).await?,
        }))
    }

    /// The recommendation rules that are on for the workspace, each asked apart from the job. One that cannot be built is
    /// left out and named in the log.
    async fn rules(
        &self,
        cx: &ModuleContext,
        scope: &TenantScope,
    ) -> Result<Vec<(PartId, Arc<dyn RecommendationRules>)>, JobError> {
        let found = cx.contributions::<dyn RecommendationRules>(scope).await?;
        for broken in &found.broken {
            tracing::warn!(part = ?broken.part, why = %broken.why, "a recommendation rule could not be built");
        }
        let working = found.working.into_iter().map(|one| {
            let apart = Apart::new(one.contract, self.rule_limit);
            (one.part, Arc::new(apart) as Arc<dyn RecommendationRules>)
        });
        Ok(working.collect())
    }
}

/// The project of a run, or nothing when it is gone.
async fn project_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    id: Uuid,
) -> Result<Option<Project>, JobError> {
    let projects = cx.service::<dyn Projects>(scope).await?;
    let found = projects.find(call, ProjectId(id)).await?;
    Ok(found.ok())
}

/// Reserves the units of a run in the month of the workspace. A run whose units cannot be reserved does not start.
async fn reserve(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    txn: &TenantTxn,
    units: u64,
) -> Result<bool, JobError> {
    if units == 0 {
        return Ok(true);
    }
    let usage = cx.service::<dyn Usage>(scope).await?;
    Ok(usage.reserve(call, txn, Reserve { units }).await?)
}

/// Keeps the findings of a running run with an action for each recommendation and the rows its figures count, and says
/// it completed.
async fn end_completed(
    cx: &ModuleContext,
    txn: TenantTxn,
    row: &run::Model,
    domain: &str,
    result: &RunResult,
) -> Result<(), JobError> {
    let now = cx.now();
    if !runs::complete(&txn, row.id, result, now).await? {
        txn.rollback().await?;
        return Ok(());
    }
    held::forget(&txn, row.id).await?;
    actions::add(cx, &txn, row, &result.recommendations, now).await?;
    if let Some(completed) = runs::by_id(&txn, row.id).await? {
        figures::keep(cx, &txn, domain, &[completed]).await?;
    }
    finished(cx, &txn, row, Finish::Completed).await?;
    txn.commit().await?;
    Ok(())
}

/// Ends a run that has not ended with a sentence, and says it failed.
async fn end_failed(
    cx: &ModuleContext,
    txn: TenantTxn,
    row: &run::Model,
    sentence: &str,
) -> Result<(), JobError> {
    if !runs::fail(&txn, row.id, sentence, cx.now()).await? {
        txn.rollback().await?;
        return Ok(());
    }
    held::forget(&txn, row.id).await?;
    finished(cx, &txn, row, Finish::Failed).await?;
    txn.commit().await?;
    Ok(())
}

async fn finished(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &run::Model,
    status: Finish,
) -> Result<(), JobError> {
    let event = RunFinished {
        run_id: RunId(row.id),
        project_id: ProjectId(row.project_id),
        status,
        capability: row.capability.clone(),
        completed_at: cx.now(),
        trigger: None,
    };
    cx.events().emit(txn, &event).await?;
    Ok(())
}
