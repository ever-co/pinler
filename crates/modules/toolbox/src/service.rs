// SPDX-License-Identifier: Apache-2.0
//! The toolbox for other modules, `toolbox.jobs@1`: the same jobs, budgets and switch for people as on the page. The
//! calls of a run are always made by a job, so a run goes on when the module that asked for it goes away. The module
//! waits for a moment, and gets the run as it is then.

use std::time::{Duration, Instant};

use ever_pinler_catalog_api::Catalog;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_toolbox_api::{
    AskPrice, JobPrice, JobRun, PeopleSearch, ReadRuns, RunFailure, StartRun, ToolRunId, ToolUsed,
    ToolboxJobs, key_in_use,
};
use serde_json::{Map, Value, json};
use url::Url;

use crate::job_start::{self, Ready, Request, Starter};
use crate::library::Library;
use crate::people;
use crate::run_operations::NOT_IN_DEMO;
use crate::runs::table::Model;
use crate::runs::{ERASED, is_unknown, is_working, starter_named, state_of, store};
use crate::views::ToolboxJobInput;

/// The longest a module waits for the end of a run.
const PATIENCE: Duration = Duration::from_secs(10);
/// What is left of the time of a caller for the way back.
const WAY_BACK: time::Duration = time::Duration::seconds(1);
const LOOK_AGAIN: Duration = Duration::from_millis(250);

pub(crate) struct JobsService(pub(crate) ModuleContext);

impl JobsService {
    async fn workspace(&self, scope: &TenantScope) -> Answer<Workspace> {
        let id = scope.workspace();
        let found = self.0.workspaces().get(id).await;
        let found = found.map_err(|error| unread(&error))?;
        found.ok_or_else(|| CallError::permanent("no_workspace", format!("workspace {id}")))
    }

    async fn by_key(&self, scope: &TenantScope, key: &str) -> Answer<Option<Model>> {
        let read = async {
            let txn = self.0.txn(scope).await?;
            let run = store::by_key(&txn, Some(key)).await?;
            txn.rollback().await?;
            Ok(run)
        };
        read.await.map_err(|error| unread(&error))
    }

    async fn present(&self, scope: &TenantScope, run: Model) -> Result<Model, DbErr> {
        let txn = self.0.txn(scope).await?;
        let now = store::find(&txn, run.id).await?;
        txn.rollback().await?;
        Ok(now.unwrap_or(run))
    }

    /// Looks at a run until it ended or the service goes on with its work, for as long as the caller can wait. A run that
    /// cannot be read at the moment goes on all the same.
    async fn awaited(&self, scope: &TenantScope, call: &Call, mut run: Model) -> Model {
        let left = call.deadline - self.0.now() - WAY_BACK;
        let patience = Duration::try_from(left).unwrap_or_default().min(PATIENCE);
        let began = Instant::now();
        while is_working(&run) && run.work.is_none() && began.elapsed() + LOOK_AGAIN <= patience {
            tokio::time::sleep(LOOK_AGAIN).await;
            if let Ok(now) = self.present(scope, run.clone()).await {
                run = now;
            }
        }
        run
    }

    async fn catalog(&self, scope: &TenantScope) -> Answer<std::sync::Arc<Library>> {
        let library = Library::for_scope(&self.0, scope).await;
        library.map_err(|error| unread(&error))
    }

    /// The run a start gets, which another start with the same key may have begun.
    async fn given(&self, scope: &TenantScope, run: Model, start: &StartRun) -> Answer<JobRun> {
        // Of a run without its content nothing says which input it had.
        let has_this_input = run.state == ERASED
            || run.input.as_object() == Some(&start.input)
                && run.not_kept == json!(start.leave_out);
        let is_same = run.project_id == Some(start.project.0)
            && run.job.as_ref() == Some(&start.job)
            && has_this_input;
        if !is_same {
            return Err(key_in_use(&start.key));
        }
        let library = self.catalog(scope).await?;
        shown(&library.catalog, run)
    }
}

#[async_trait]
impl ToolboxJobs for JobsService {
    async fn price(&self, call: &Call, ask: AskPrice) -> Answer<Result<JobPrice, Problem>> {
        let scope = call.scope()?;
        let workspace = self.workspace(&scope).await?;
        let asked = input(ask.input, None);
        let offered = async {
            let ready = Ready::find(&self.0, (&scope, &workspace), (&ask.job, &asked)).await?;
            Ok(ready.offer())
        };
        let offered = answered(offered.await)?;
        Ok(offered.map(|offer| JobPrice {
            most_usd: offer.most_usd,
            waits: offer.waits,
        }))
    }

    async fn run(&self, call: &Call, start: StartRun) -> Answer<Result<JobRun, Problem>> {
        start.check()?;
        let scope = call.scope()?;
        let workspace = self.workspace(&scope).await?;
        if workspace.kind == WorkspaceKind::Demo {
            return Ok(Err(Problem::forbidden("DEMO_UNAVAILABLE", NOT_IN_DEMO)));
        }
        if let Some(run) = self.by_key(&scope, &start.key).await? {
            let run = self.awaited(&scope, call, run).await;
            return self.given(&scope, run, &start).await.map(Ok);
        }
        let what_for = serde_json::to_value(&start.what_for);
        let what_for =
            what_for.map_err(|error| CallError::permanent("not_written", error.to_string()))?;
        let by = Starter {
            name: starter_named(&start.actor),
            request: Some(Request {
                key: start.key.clone(),
                project: start.project.0,
                what_for,
                leave_out: start.leave_out.clone(),
            }),
        };
        let asked = input(start.input.clone(), start.most_usd);
        let place = (&scope, &workspace);
        let run = job_start::start_in_a_job(&self.0, place, (&start.job, &asked), by).await;
        match answered(run)? {
            Ok(run) => {
                let run = self.awaited(&scope, call, run).await;
                self.given(&scope, run, &start).await.map(Ok)
            }
            Err(problem) => Ok(Err(problem)),
        }
    }

    async fn read(&self, call: &Call, ask: ReadRuns) -> Answer<Vec<JobRun>> {
        ask.check()?;
        let scope = call.scope()?;
        let ids = ask.ids.iter().map(|id| id.uuid()).collect();
        let read = async {
            let txn = self.0.txn(&scope).await?;
            let runs = store::of_project(&txn, ask.project.0, (ids, ask.keys)).await?;
            txn.rollback().await?;
            Ok(runs)
        };
        let runs = read.await.map_err(|error| unread(&error))?;
        let library = self.catalog(&scope).await?;
        let runs = runs.into_iter();
        runs.map(|run| shown(&library.catalog, run)).collect()
    }

    async fn people_search(&self, call: &Call, _: Nothing) -> Answer<PeopleSearch> {
        let scope = call.scope()?;
        let read = async {
            let txn = self.0.txn(&scope).await?;
            let changes = people::changes(&txn, 1).await?;
            txn.rollback().await?;
            Ok(changes)
        };
        let changes = read.await.map_err(|error| unread(&error))?;
        let latest = changes.into_iter().next();
        let on = latest.filter(|change| change.turned_on);
        Ok(PeopleSearch {
            on: on.is_some(),
            purpose: on.and_then(|change| change.purpose),
        })
    }
}

/// What a job is given: the service leaves the choice of the tools to the toolbox.
const fn input(input: Map<String, Value>, most_usd: Option<f64>) -> ToolboxJobInput {
    ToolboxJobInput {
        input,
        tools: Vec::new(),
        most_usd,
    }
}

/// A refusal is an answer, and what the server could not do is not.
fn answered<T>(result: ApiResult<T>) -> Answer<Result<T, Problem>> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(error) if error.problem.status < 500 => Ok(Err(*error.problem)),
        Err(error) => {
            let log = error.log.unwrap_or(error.problem.message);
            Err(CallError::retry("not_started", log))
        }
    }
}

fn unread(error: &DbErr) -> CallError {
    CallError::retry("database", error.to_string())
}

/// A run as the module that asked for it reads it. A service that is gone from the catalog keeps its name and has no site.
fn shown(catalog: &Catalog, run: Model) -> Answer<JobRun> {
    let state = state_of(&run);
    let what_for = run.what_for.map(serde_json::from_value::<RecordRef>);
    let what_for = what_for.and_then(Result::ok);
    let request = run.request_key.zip(run.project_id).zip(what_for);
    let Some((((key, project), what_for), job)) = request.zip(run.job) else {
        let log = format!("the run {} was not asked for by a module", run.id);
        return Err(CallError::permanent("not_readable", log));
    };
    let provider = catalog.providers.get(&run.service);
    let home = provider.and_then(|provider| Url::parse(&provider.home).ok());
    let host = home.and_then(|home| home.host_str().map(str::to_owned));
    let failure = run.error_code.map(|code| RunFailure {
        outcome_known: !is_unknown(&code),
        message: run.error.unwrap_or_default(),
        code,
    });
    Ok(JobRun {
        id: ToolRunId(run.id),
        key,
        project: ProjectId(project),
        job,
        what_for,
        state,
        tool: ToolUsed {
            id: run.tool,
            service: provider.map_or(run.service, |provider| provider.title.clone()),
            host: host.unwrap_or_default(),
        },
        result: run.result,
        failure,
        cost_usd: run.cost_usd,
        personal: run.personal,
        started_at: run.started_at,
        finished_at: run.finished_at,
        keep_until: run.keep_until,
    })
}
