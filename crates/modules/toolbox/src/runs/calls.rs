// SPDX-License-Identifier: Apache-2.0
//! The calls of a run. Whatever can keep a call from being made is asked before it: whether the tool is there and
//! connected, what this input can cost, the highest price, people search and the budgets. The price is held and the call
//! is written down in one step, and only then it goes out. What it answered is written before anything else is done, and
//! again and again when the database is away: it may be paid for, and it is nowhere else.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ever_pinler_catalog_api::{Catalog, Cost, Rates};
use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_tool_runner_api::{KEY_REFUSED, Priced, RunRequest, ToolRunner};
use ever_pinler_toolbox_api::{RunFinished, ToolRunId};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use super::job::{WAIT_FOR_TOOLS, to_ask, to_run, withdraw_lost};
use super::table::Model;
use super::{
    ABOVE_HIGHEST_PRICE, LONGEST_WAIT_SECONDS, NOT_AVAILABLE, NOT_FOUND, NOT_STARTED, OVER_BUDGET,
    PEOPLE_SEARCH_OFF, deadline, has_unknown_outcome, is_free, is_within, is_working, left_out,
    move_on, pass_over, release, request_again, settle, state_of, stop, store, whose_key, work,
};
use crate::budgets;
use crate::connections::{self, Connected};
use crate::job_start::takes_a_while;
use crate::library::Library;
use crate::operations::runner_for;
use crate::people;
use crate::rates;
use crate::run_operations::not_connected;

/// The longest one call may take, in seconds. Work that takes longer is asked about.
pub(crate) const LONGEST_CALL_SECONDS: u64 = 300;
/// How long an answer is offered to a database that is away, and how often.
pub(crate) const SAVING: Duration = Duration::from_mins(10);
const SAVE_AGAIN: Duration = Duration::from_secs(1);

/// Where the calls of a run are made.
#[derive(Clone, Copy)]
pub(crate) struct Going<'a> {
    pub(crate) cx: &'a ModuleContext,
    pub(crate) workspace: &'a Workspace,
}

impl Going<'_> {
    fn scope(&self) -> TenantScope {
        TenantScope::for_workspace(self.workspace.id)
    }
}

/// What the services of a workspace are at the moment.
struct Services<'a> {
    catalog: &'a Catalog,
    connected: &'a Connected,
    rates: &'a Rates,
}

/// A call that is about to go out. Its price is held, and the run says that it is out.
pub(crate) struct Making {
    run: Model,
    runner: Arc<dyn ToolRunner>,
    request: RunRequest,
    longest_seconds: u64,
}

/// What comes next for a run.
pub(crate) enum Next {
    /// This call goes out.
    Call(Box<Making>),
    /// The call takes longer than its caller waits, so a job makes it.
    InAJob(Box<Model>),
    /// No call: the run ended, the service goes on with its work, or a call is out already.
    None(Box<Model>),
}

/// What happens when a run goes on with its next tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Then {
    /// The caller makes the call.
    Return,
    /// A job makes it.
    Queue,
}

/// What follows when a run was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    /// Nothing: the run ended without a call.
    Nothing,
    /// The service goes on with its work, which is asked about at this moment.
    AskAt(OffsetDateTime, Then),
    /// The call is over. A run of a job goes on with its next tool where that is allowed; a call that was free lets it go
    /// on also when its answer was lost.
    MoveOn { was_free: bool, then: Then },
}

/// Finds the next call of a run that was just read, and holds its price. A tool that cannot be asked is passed over with
/// why, and a call that could pass a budget ends the run. The caller of a run who waits since a moment gets it back when
/// the call would take too long. Nothing was paid when this fails.
pub(crate) async fn next_call(
    going: Going<'_>,
    mut run: Model,
    waiting_since: Option<OffsetDateTime>,
) -> Result<Next, DbErr> {
    if !is_working(&run) || run.work.is_some() || run.is_asking {
        return Ok(Next::None(Box::new(run)));
    }
    let cx = going.cx;
    let scope = going.scope();
    let library = Library::for_scope(cx, &scope).await?;
    let connected = connections::of_scope(cx, &scope).await?;
    let rates = rates::today(cx).await;
    let services = Services {
        catalog: &library.catalog,
        connected: &connected,
        rates: &rates,
    };
    let as_read = run.clone();
    loop {
        let refused = match prepared(going, &services, &run).await {
            Err(why) => why,
            Ok((runner, request, priced)) => {
                let waited_long = |since: OffsetDateTime| cx.now() - since > WAIT_FOR_TOOLS;
                if waiting_since.is_some_and(|since| takes_a_while(&priced) || waited_long(since)) {
                    return in_a_job(going, as_read).await;
                }
                match held(going, &run, (services.catalog, &request), &priced).await? {
                    Held::Now(run) => {
                        return Ok(Next::Call(Box::new(Making {
                            run: *run,
                            runner,
                            request,
                            longest_seconds: priced.longest_seconds,
                        })));
                    }
                    Held::ByAnother(run) => return Ok(Next::None(run)),
                    Held::Stopped(why) => {
                        stop(&mut run, &why, cx.now());
                        let ended = written_once(cx, &run, After::Nothing).await?;
                        return Ok(Next::None(Box::new(ended)));
                    }
                    Held::ForNobody(why) => {
                        run.next_tools = json!([]);
                        why
                    }
                    Held::PassedOver(why) => why,
                }
            }
        };
        if !pass_over(&mut run, &refused, cx.now()) {
            let ended = written_once(cx, &run, After::Nothing).await?;
            return Ok(Next::None(Box::new(ended)));
        }
    }
}

/// The plugin, the request and the price of the present tool of a run, or why it is not asked.
async fn prepared(
    going: Going<'_>,
    services: &Services<'_>,
    run: &Model,
) -> Result<(Arc<dyn ToolRunner>, RunRequest, Priced), CallError> {
    let known = (services.catalog, services.connected, services.rates);
    let request = request_again(known, run).ok_or_else(|| {
        CallError::permanent(NOT_FOUND, "the tool is not in the catalog any more")
            .person("The tool is not in the catalog any more.")
    })?;
    if !services.connected.can_run(&request.provider) {
        let refused = not_connected(&request.provider);
        let error = CallError::permanent(KEY_REFUSED, "the workspace has no connection for it");
        return Err(CallError {
            code: refused.code,
            ..error.person(refused.message)
        });
    }
    let runner = runner_for(going.cx, &going.scope(), &request.tool).await;
    let runner = runner.map_err(|why| {
        CallError::permanent(NOT_AVAILABLE, why.to_string())
            .person("The plugin that runs this tool is not available.")
    })?;
    let call = going.cx.call(going.workspace);
    let priced = runner.price(&call, request.clone()).await;
    let priced = priced.unwrap_or(Priced {
        most: Cost::unknown(),
        waits: false,
        longest_seconds: LONGEST_WAIT_SECONDS,
    });
    if !is_within(run, priced.most.usd) {
        let log = format!("the call can cost {:?}", priced.most.usd);
        return Err(CallError::permanent(ABOVE_HIGHEST_PRICE, log)
            .person("It would pass the highest price of the run."));
    }
    Ok((runner, request, priced))
}

/// What came of holding the price of a call.
enum Held {
    /// It is held, and the run says that the call is out.
    Now(Box<Model>),
    /// Somebody else wrote the run meanwhile. This is how it is now.
    ByAnother(Box<Model>),
    /// This tool may not be asked.
    PassedOver(CallError),
    /// No tool of the run may be asked any more.
    Stopped(CallError),
    /// The person it is run for is erased. No tool is asked any more, and the run ends with the last one it asked.
    ForNobody(CallError),
}

/// Asks whether the call may be made and holds what it can cost, on top of what the run cost so far. It is one
/// transaction, so two runs started together are counted one after the other.
async fn held(
    going: Going<'_>,
    run: &Model,
    (catalog, request): (&Catalog, &RunRequest),
    priced: &Priced,
) -> Result<Held, DbErr> {
    let cx = going.cx;
    let txn = cx.txn(&going.scope()).await?;
    let is_about_persons = run.personal || people::is_personal(catalog, &request.tool);
    if is_about_persons && !people::is_on_in(&txn).await? {
        txn.rollback().await?;
        let off = CallError::permanent(PEOPLE_SEARCH_OFF, "people search was switched off");
        return Ok(Held::PassedOver(
            off.person("People search is off in this workspace."),
        ));
    }
    let spent = run.cost_usd.unwrap_or_default();
    let asked = budgets::Asked {
        started_by: &run.started_by,
        most: priced.most.usd.map(|most| most + spent),
        run: Some(run.id),
    };
    if budgets::check(&txn, &asked, cx.now()).await?.is_err() {
        txn.rollback().await?;
        let over = CallError::permanent(OVER_BUDGET, "the next tool could pass a budget");
        return Ok(Held::Stopped(over.person(
            "The next tool could pass a budget, so it was not asked.",
        )));
    }
    let input: Map<String, Value> = serde_json::from_value(run.input.clone()).unwrap_or_default();
    let mut asks = run.clone();
    whose_key(request).clone_into(&mut asks.key);
    asks.left_out = left_out(&request.tool, &input);
    asks.held_usd = priced.most.usd;
    asks.asked_at = Some(cx.now());
    asks.is_asking = true;
    if let Some(saved) = store::save(&txn, asks).await? {
        if saved.person_gone {
            txn.rollback().await?;
            let gone = CallError::permanent(NOT_STARTED, "the person it is run for is erased");
            return Ok(Held::ForNobody(gone));
        }
        txn.commit().await?;
        return Ok(Held::Now(Box::new(saved)));
    }
    let there = store::find(&txn, run.id).await?;
    txn.rollback().await?;
    Ok(Held::ByAnother(Box::new(
        there.unwrap_or_else(|| run.clone()),
    )))
}

/// Leaves the next call of a run to a job.
async fn in_a_job(going: Going<'_>, run: Model) -> Result<Next, DbErr> {
    let cx = going.cx;
    let txn = cx.txn(&going.scope()).await?;
    withdraw_lost(cx, &txn, run.id).await?;
    cx.jobs().add(&txn, to_run(&run)).await?;
    txn.commit().await?;
    Ok(Next::InAJob(Box::new(run)))
}

/// Makes a call and writes what it answered.
pub(crate) async fn make(going: Going<'_>, making: Making, then: Then) -> Result<Model, DbErr> {
    let cx = going.cx;
    let Making {
        mut run,
        runner,
        request,
        longest_seconds,
    } = making;
    let was_free = is_free(&run, &request.tool);
    let mut call = cx.call(going.workspace);
    call.deadline = deadline(longest_seconds.min(LONGEST_CALL_SECONDS), cx.now());
    let answer = runner.run(&call, request).await;
    let now = cx.now();
    let after = match settle(&mut run, answer, now) {
        Some(pause) => {
            run.work_until = Some(deadline(longest_seconds, now));
            After::AskAt(work::next_question(&run, pause, now), then)
        }
        None => After::MoveOn { was_free, then },
    };
    written(cx, run, after).await
}

/// Makes the calls of a run while its caller waits: its tool, and after a miss the next ones, as long as each is short
/// and the caller has not waited too long. What is left goes on in a job.
async fn while_waiting(going: Going<'_>, mut run: Model) -> Result<Model, DbErr> {
    let since = going.cx.now();
    loop {
        run = match Box::pin(next_call(going, run, Some(since))).await? {
            Next::Call(making) => Box::pin(make(going, *making, Then::Return)).await?,
            Next::InAJob(run) | Next::None(run) => return Ok(*run),
        };
    }
}

/// The same beside the request that waits for it. The calls go on when the caller goes away: what a service did is paid
/// for, whether or not somebody still waits.
pub(crate) async fn while_waited_for(
    cx: &ModuleContext,
    workspace: &Workspace,
    run: Model,
) -> Result<Model, DbErr> {
    let (cx, workspace) = (cx.clone(), workspace.clone());
    let calls = async move {
        let going = Going {
            cx: &cx,
            workspace: &workspace,
        };
        Box::pin(while_waiting(going, run)).await
    };
    let ended = tokio::spawn(calls).await;
    ended.map_err(|error| DbErr::Custom(format!("the calls of a run stopped: {error}")))?
}

/// Writes what a run came to. When the database is away it is offered again for a while.
pub(crate) async fn written(cx: &ModuleContext, run: Model, after: After) -> Result<Model, DbErr> {
    let began = Instant::now();
    let mut is_told = false;
    loop {
        let error = match written_once(cx, &run, after).await {
            Ok(saved) => return Ok(saved),
            Err(error) => error,
        };
        if began.elapsed() >= SAVING {
            tracing::error!(run = %run.id, %error, "the answer of a tool could not be written");
            return Err(error);
        }
        if !is_told {
            tracing::warn!(run = %run.id, %error, "the answer of a tool is offered again");
            is_told = true;
        }
        tokio::time::sleep(SAVE_AGAIN).await;
    }
}

/// Writes a run with what follows from it. When somebody else wrote it meanwhile, it comes back as it is now.
pub(crate) async fn written_once(
    cx: &ModuleContext,
    run: &Model,
    after: After,
) -> Result<Model, DbErr> {
    let scope = TenantScope::for_workspace(WorkspaceId(run.workspace_id));
    let mut next = run.clone();
    let mut goes_on = match after {
        After::MoveOn { was_free, .. } => move_on(&mut next, was_free),
        After::Nothing | After::AskAt(..) => false,
    };
    release(&mut next);
    let txn = cx.txn(&scope).await?;
    let mut saved = store::save(&txn, next).await?;
    if saved.is_none() && after != After::Nothing && !has_unknown_outcome(run) {
        goes_on = false;
        let mut answered = run.clone();
        answered.next_tools = json!([]);
        release(&mut answered);
        saved = store::save_after_all(&txn, answered).await?;
    }
    let Some(mut saved) = saved else {
        let there = store::find(&txn, run.id).await?;
        txn.rollback().await?;
        return Ok(there.unwrap_or_else(|| run.clone()));
    };
    if saved.person_gone && (goes_on || !is_working(&saved)) {
        // It was run for a person who is erased, so nothing is left of it but the tool and what it cost.
        goes_on = false;
        let emptied = store::empty(&txn, run, cx.now()).await?;
        saved = emptied.unwrap_or(saved);
    }
    if let After::AskAt(at, then) = after {
        if then == Then::Return {
            withdraw_lost(cx, &txn, saved.id).await?;
        }
        cx.jobs().add(&txn, to_ask(&saved, at)).await?;
    }
    let is_queued = matches!(
        after,
        After::MoveOn {
            then: Then::Queue,
            ..
        }
    );
    if goes_on && is_queued {
        cx.jobs().add(&txn, to_run(&saved)).await?;
    }
    if !is_working(&saved) {
        cx.events().emit(&txn, &finished(&saved)).await?;
    }
    txn.commit().await?;
    Ok(saved)
}

/// What the others hear of a run that ended.
fn finished(run: &Model) -> RunFinished {
    RunFinished {
        run_id: ToolRunId(run.id),
        project_id: run.project_id.map(ProjectId),
        job: run.job.clone(),
        state: state_of(run),
        personal: run.personal,
    }
}
