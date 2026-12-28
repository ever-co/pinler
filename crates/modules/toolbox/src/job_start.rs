// SPDX-License-Identifier: Apache-2.0
//! The start of a job: which tools are asked and in which order, what they can cost at most, and the run that is kept
//! before the first call. The operation of the page and the service for other modules start a job in the same way.

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_catalog_api::{Catalog, Job, Rates, Tool};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_tool_runner_api::Priced;
use ever_pinler_toolbox_api::{
    check_input, check_leave_out, job_not_found, no_tool, people_search_off,
};
use sea_orm::prelude::Uuid;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use crate::budgets;
use crate::connections::{self, Connected};
use crate::library::Library;
use crate::operations::{request_of, runner_for};
use crate::people;
use crate::rates;
use crate::runs::calls::while_waited_for;
use crate::runs::job::{to_end_if_lost, to_erase, to_run};
use crate::runs::table::Model;
use crate::runs::{LONGEST_WAIT_SECONDS, begun, is_at_most, left_out, store};
use crate::views::ToolboxJobInput;

/// The workspace a job is started in.
pub(crate) type Place<'a> = (&'a TenantScope, &'a Workspace);
/// The tools, the connections of the workspace and the rates of today.
pub(crate) type Services<'a, 'b> = (&'a Catalog, &'b Connected, &'b Rates);

/// Who starts a job.
pub(crate) struct Starter {
    /// Their name in the history of runs, such as `person:<id>`.
    pub(crate) name: String,
    /// What another module calls the run, when one asks.
    pub(crate) request: Option<Request>,
}

/// How a module knows its run again.
pub(crate) struct Request {
    /// The same key is the same run.
    pub(crate) key: String,
    /// The project it is for.
    pub(crate) project: Uuid,
    /// The record it is run for, as JSON.
    pub(crate) what_for: Value,
    /// The fields of the answer that are never kept.
    pub(crate) leave_out: BTreeSet<String>,
}

/// The most a job can cost, and whether one of its tools takes a while.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Offer {
    pub(crate) most_usd: Option<f64>,
    pub(crate) waits: bool,
}

/// A tool that can be asked with an input.
pub(crate) struct Choice<'a> {
    pub(crate) tool: &'a Tool,
    /// What its runner says a call with this input can cost, when it says so.
    priced: Option<Priced>,
}

impl Choice<'_> {
    /// The most a call can cost.
    pub(crate) fn most(&self) -> Option<f64> {
        let priced = self.priced.as_ref();
        priced.and_then(|priced| priced.most.usd)
    }
}

/// What a tool has to fit to be asked.
pub(crate) struct Terms<'a> {
    pub(crate) input: &'a Map<String, Value>,
    /// The highest price of one call.
    pub(crate) most_usd: Option<f64>,
    /// Whether people search is on.
    pub(crate) people_on: bool,
}

/// A job that can run for a workspace with an input.
pub(crate) struct Ready {
    library: Arc<Library>,
    connected: Connected,
    rates: Rates,
    job: Job,
    /// The names of the tools it asks one after another, at least one.
    tools: Vec<String>,
    offer: Offer,
}

impl Ready {
    /// Checks a job and its input, and finds the tools that can do it: those the caller named, in its order, or else
    /// every tool of the job, the cheapest for this input first.
    pub(crate) async fn find(
        cx: &ModuleContext,
        place: Place<'_>,
        (job, asked): (&str, &ToolboxJobInput),
    ) -> ApiResult<Self> {
        let (scope, _) = place;
        let library = Library::for_scope(cx, scope).await?;
        let job = library.catalog.jobs.get(job).ok_or_else(job_not_found)?;
        let job = job.clone();
        let people_on = people::is_on(cx, scope).await?;
        if job.personal && !people_on {
            return Err(people_search_off().into());
        }
        let problems = job.input.problems(&asked.input);
        if !problems.is_empty() {
            return Err(check_input(problems).into());
        }
        let rates = rates::today(cx).await;
        let connected = connections::of_scope(cx, scope).await?;
        let terms = Terms {
            input: &asked.input,
            most_usd: asked.most_usd,
            people_on,
        };
        let services = (&library.catalog, &connected, &rates);
        let candidates = candidates(&library.catalog, &job.id, &asked.tools);
        let mut choices = askable(cx, place, services, candidates, &terms).await;
        if choices.is_empty() {
            return Err(no_tool().into());
        }
        if asked.tools.is_empty() {
            cheapest_first(&mut choices);
        }
        let offer = offer_of(&choices, asked.most_usd);
        let tools = choices.iter().map(|choice| choice.tool.id.clone());
        let tools = tools.collect();
        Ok(Self {
            library,
            connected,
            rates,
            job,
            tools,
            offer,
        })
    }

    fn tools(&self) -> impl Iterator<Item = &Tool> {
        let known = &self.library.catalog.tools;
        self.tools.iter().filter_map(|tool| known.get(tool))
    }

    /// The most a run can cost.
    pub(crate) const fn offer(&self) -> Offer {
        self.offer
    }

    /// Refuses to leave out what the job does not give, so that a mistake in a name is seen before anything is paid.
    fn check_leave_out(&self, by: &Starter) -> ApiResult<()> {
        let request = by.request.as_ref();
        let is_given = |name: &str| self.job.output.properties.contains(name);
        let problem = request.and_then(|request| check_leave_out(&request.leave_out, is_given));
        problem.map_or(Ok(()), |problem| Err(problem.into()))
    }

    /// The row of the run, about to ask its first tool.
    fn begun(
        &self,
        id: Uuid,
        asked: &ToolboxJobInput,
        by: Starter,
        started: OffsetDateTime,
    ) -> ApiResult<Model> {
        let mut tools = self.tools();
        let first = tools.next().ok_or_else(no_tool)?;
        let known = first.input.only_known(&asked.input);
        let services = (&self.library.catalog, &self.connected);
        let request = request_of(services, first, known, &self.rates)?;
        let mut run = begun(id, &request, by.name, started);
        run.job = Some(self.job.id.clone());
        run.input = Value::Object(asked.input.clone());
        run.left_out = left_out(first, &asked.input);
        run.next_tools = json!(self.tools.iter().skip(1).collect::<Vec<_>>());
        run.most_usd = asked.most_usd;
        run.held_usd = self.offer.most_usd;
        if let Some(request) = by.request {
            run.request_key = Some(request.key);
            run.project_id = Some(request.project);
            run.what_for = Some(request.what_for);
            run.not_kept = json!(request.leave_out);
        }
        Ok(run)
    }
}

/// Starts a job and makes its calls while the caller waits. What goes on longer is left to a job: the run comes back still
/// working.
pub(crate) async fn start(
    cx: &ModuleContext,
    place: Place<'_>,
    (job, asked): (&str, &ToolboxJobInput),
    by: Starter,
) -> ApiResult<Model> {
    let ready = Ready::find(cx, place, (job, asked)).await?;
    let run = ready.begun(cx.ids().next(), asked, by, cx.now())?;
    match keep(cx, place.0, run, Calls::WhileWaitedFor).await? {
        Kept::There(run) => Ok(run),
        Kept::New(run) => Ok(while_waited_for(cx, place.1, run).await?),
    }
}

/// Starts a job and leaves its calls to a job of the queue. When the workspace has a run with the key of the request, that
/// one comes back and nothing starts.
pub(crate) async fn start_in_a_job(
    cx: &ModuleContext,
    place: Place<'_>,
    (job, asked): (&str, &ToolboxJobInput),
    by: Starter,
) -> ApiResult<Model> {
    let ready = Ready::find(cx, place, (job, asked)).await?;
    ready.check_leave_out(&by)?;
    let run = ready.begun(cx.ids().next(), asked, by, cx.now())?;
    match keep(cx, place.0, run, Calls::InAJob).await? {
        Kept::There(run) | Kept::New(run) => Ok(run),
    }
}

/// Who makes the calls of a run that starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Calls {
    WhileWaitedFor,
    InAJob,
}

/// What came of writing a run down.
enum Kept {
    /// It is written, and its calls come next.
    New(Model),
    /// The workspace has one with its key already, which another call started.
    There(Model),
}

/// Asks the budgets at the most the run may cost and keeps it, with the jobs that go on with it and erase it.
async fn keep(
    cx: &ModuleContext,
    scope: &TenantScope,
    run: Model,
    calls: Calls,
) -> ApiResult<Kept> {
    let key = run.request_key.clone();
    let txn = cx.txn(scope).await?;
    let held = budgets::Asked::new(&run.started_by, run.held_usd);
    let allowed = budgets::check(&txn, &held, run.started_at).await?;
    let added = match allowed {
        Ok(()) => store::add_once(&txn, run).await?,
        Err(problem) => {
            // The run with this key may be the one that used the budget up while this call waited for it.
            let there = store::by_key(&txn, key.as_deref()).await?;
            txn.rollback().await?;
            return there.map(Kept::There).ok_or_else(|| problem.into());
        }
    };
    let Some(run) = added else {
        let there = store::by_key(&txn, key.as_deref()).await?;
        txn.rollback().await?;
        let lost = || ApiError::internal("a run that is there was not found by its key");
        return there.map(Kept::There).ok_or_else(lost);
    };
    cx.jobs().add(&txn, to_erase(&run)).await?;
    let next = match calls {
        Calls::WhileWaitedFor => to_end_if_lost(&run, LONGEST_WAIT_SECONDS),
        Calls::InAJob => to_run(&run),
    };
    cx.jobs().add(&txn, next).await?;
    txn.commit().await?;
    Ok(Kept::New(run))
}

/// Whether a run at this price goes on in the background.
pub(crate) const fn takes_a_while(priced: &Priced) -> bool {
    priced.waits || priced.longest_seconds > LONGEST_WAIT_SECONDS
}

/// The most a run can cost that asks each of these tools in turn, and no more than the highest price the caller set.
pub(crate) fn offer_of(choices: &[Choice<'_>], highest: Option<f64>) -> Offer {
    let all: Option<f64> = choices.iter().map(Choice::most).sum();
    let most_usd = match (all, highest) {
        (Some(all), Some(highest)) => Some(all.min(highest)),
        (all, highest) => all.or(highest),
    };
    let mut priced = choices.iter().filter_map(|choice| choice.priced.as_ref());
    Offer {
        most_usd,
        waits: priced.any(takes_a_while),
    }
}

/// What the runner of a tool says that a call with this input can cost.
async fn priced_by(
    cx: &ModuleContext,
    (scope, workspace): Place<'_>,
    (catalog, connected, rates): Services<'_, '_>,
    tool: &Tool,
    input: &Map<String, Value>,
) -> Option<Priced> {
    let known = tool.input.only_known(input);
    let request = request_of((catalog, connected), tool, known, rates).ok()?;
    let runner = runner_for(cx, scope, tool).await.ok()?;
    runner.price(&cx.call(workspace), request).await.ok()
}

/// The tools that may do a job: those the caller named, in its order, or else every tool of the job.
fn candidates<'a>(catalog: &'a Catalog, job: &'a str, named: &[String]) -> Vec<&'a Tool> {
    if named.is_empty() {
        return catalog.tools_for(job).collect();
    }
    let named = named.iter().filter_map(|id| catalog.tools.get(id));
    named
        .filter(|tool| tool.does.as_deref() == Some(job))
        .collect()
}

/// Those of these tools that can be asked: they take the input, can run for the workspace (they need no key, or its key
/// is kept), are about persons only where people search is on, and a call with this input costs at most the highest
/// price. A tool whose price is not known fits no highest price.
pub(crate) async fn askable<'a>(
    cx: &ModuleContext,
    place: Place<'_>,
    services: Services<'a, '_>,
    candidates: Vec<&'a Tool>,
    terms: &Terms<'_>,
) -> Vec<Choice<'a>> {
    let (catalog, connected, _) = services;
    let mut askable = Vec::new();
    for tool in candidates {
        let provider = catalog.provider_of(tool);
        let can_run = provider.is_some_and(|provider| connected.can_run(provider));
        let may_ask = terms.people_on || !people::is_personal(catalog, tool);
        let known = tool.input.only_known(terms.input);
        if !can_run || !may_ask || !tool.input.problems(&known).is_empty() {
            continue;
        }
        let priced = priced_by(cx, place, services, tool, terms.input).await;
        let choice = Choice { tool, priced };
        let fits = |highest| {
            let most = choice.most();
            most.is_some_and(|most| is_at_most(most, highest))
        };
        if terms.most_usd.is_none_or(fits) {
            askable.push(choice);
        }
    }
    askable
}

/// Puts the tool that costs the least for the input first, and those without a known price last.
pub(crate) fn cheapest_first(choices: &mut [Choice<'_>]) {
    let price = |choice: &Choice<'_>| choice.most().unwrap_or(f64::INFINITY);
    choices.sort_by(|one, other| {
        let by_price = price(one).total_cmp(&price(other));
        by_price.then_with(|| one.tool.id.cmp(&other.tool.id))
    });
}
