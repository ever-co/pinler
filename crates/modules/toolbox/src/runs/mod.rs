// SPDX-License-Identifier: Apache-2.0
//! Runs of tools: started by a person or a program, made by the plugin that runs the tool, kept for a while.
//!
//! A short run is made while its caller waits. Long work, and a tool that says one call may take longer than the usual
//! thirty seconds, goes on in the background: a job makes the call once, and further jobs ask about the work until it is done. A run is never
//! started twice, because the service may have counted it.
//!
//! A run of a job holds the tools it may ask, in order. After a miss, or a failure after which the service took nothing,
//! it goes on with the next one, as long as the highest price and the budgets allow it; a mistake in the request ends it
//! at once, because the next tool would refuse it as well. When it is not known whether the service did the work, the run
//! ends and what the call can have cost stays counted. Each tool it left is kept with why and what it cost.

pub(crate) mod calls;
pub(crate) mod job;
pub(crate) mod store;
pub(crate) mod table;
#[cfg(test)]
mod tests;
pub(crate) mod work;

use std::collections::BTreeSet;

use ever_pinler_catalog_api::{Catalog, Cost, Effect, Place, Rates, Tool};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_tool_runner_api::{
    BROKEN_ANSWER, BUSY, INPUT_REFUSED, KEY_REFUSED, NOT_REACHED, OUT_OF_CREDIT, Outcome,
    PROVIDER_FAILED, REFUSED, RunAnswer, RunRequest, TOO_MANY_REQUESTS, WORK_FAILED,
};
use ever_pinler_toolbox_api::{RunState, without_fields};
use sea_orm::prelude::Uuid;
use serde_json::{Map, Value, json};
use time::{Duration, OffsetDateTime};

use crate::connections::Connected;
use crate::operations::request_of;
use table::Try;

/// A run that may take longer goes on in the background: the usual longest time of one call.
pub(crate) const LONGEST_WAIT_SECONDS: u64 = 30;
/// How long the results about persons are kept.
const KEEP_PERSONAL: Duration = Duration::days(30);
/// How long other results are kept.
const KEEP_OTHER: Duration = Duration::days(90);
/// A call is given this much more than the tool says it may take.
const SPARE: Duration = Duration::seconds(5);
const WORKING: &str = "working";
/// The state of a run whose content is gone.
pub(crate) const ERASED: &str = "erased";
const SKIPPED: &str = "skipped";
/// Failures after which the next tool would fail the same way, or that must not be followed by another call.
const ENDS_A_JOB: [&str; 4] = [INPUT_REFUSED, STOPPED_CODE, NOT_STARTED, OVER_BUDGET];
/// The ends after which the service took nothing: it was not asked, it refused the call, or it said that its work failed.
/// Any other end leaves open whether it did the work.
const NOTHING_WAS_TAKEN: [&str; 17] = [
    KEY_REFUSED,
    OUT_OF_CREDIT,
    TOO_MANY_REQUESTS,
    BUSY,
    NOT_REACHED,
    INPUT_REFUSED,
    REFUSED,
    PROVIDER_FAILED,
    WORK_FAILED,
    OVER_BUDGET,
    ABOVE_HIGHEST_PRICE,
    PEOPLE_SEARCH_OFF,
    NEEDS_KEY,
    NEEDS_CONNECTION,
    NOT_AVAILABLE,
    NOT_FOUND,
    NOT_STARTED,
];
/// The code of a call that was not made because it could pass a budget.
const OVER_BUDGET: &str = "over_budget";
/// The code of a call that was not made because it could pass the highest price of its run.
const ABOVE_HIGHEST_PRICE: &str = "above_highest_price";
/// The code of a call that was not made because people search is off.
const PEOPLE_SEARCH_OFF: &str = "people_search_off";
/// The codes of a call that was not made because the workspace has no key for the service, or no connection to it.
pub(crate) const NEEDS_KEY: &str = "needs_key";
pub(crate) const NEEDS_CONNECTION: &str = "needs_connection";
/// The code of a call that was not made because the plugin that runs the tool is not there.
const NOT_AVAILABLE: &str = "not_available";
/// The code of a call that was not made because the tool is not in the catalog any more.
const NOT_FOUND: &str = "not_found";
/// The code of a run that stopped before its call was made.
const NOT_STARTED: &str = "not_started";
const OUTCOME_UNKNOWN: &str = "outcome_unknown";
/// The code of a run that stopped while a call was going on.
const STOPPED_CODE: &str = "stopped";
/// The code of long work that did not end in the longest time its tool may take.
const TOO_LONG: &str = "too_long";
/// Two prices that differ by less are the same: they are sums of numbers with a rounding error.
const SMALLEST_PRICE: f64 = 1e-9;

/// Who started a run, for the history.
pub(crate) fn starter_of(caller: &Principal) -> String {
    match &caller.caller {
        Caller::Account(person) | Caller::Visitor { person, .. } => format!("person:{}", person.id),
        Caller::IntegrationKey { id, .. } => format!("key:{id}"),
        Caller::LocalOwner => "owner".to_owned(),
        Caller::OperatorKey => "operator".to_owned(),
        Caller::DemoRole { id } => format!("demo:{id}"),
        Caller::PublicLink { .. } => "link".to_owned(),
        Caller::Assistant { run, .. } => format!("run:{run}"),
    }
}

/// The same for somebody another module names.
pub(crate) fn starter_named(actor: &Actor) -> String {
    match actor {
        Actor::Person(person) => format!("person:{person}"),
        Actor::Key { key, .. } => format!("key:{key}"),
        Actor::LocalOwner => "owner".to_owned(),
        Actor::OperatorKey => "operator".to_owned(),
        Actor::Module(module) => format!("module:{module}"),
        Actor::Assistant { run, .. } => format!("run:{run}"),
    }
}

/// The row of a run that starts now.
pub(crate) fn begun(
    id: Uuid,
    request: &RunRequest,
    started_by: String,
    now: OffsetDateTime,
) -> table::Model {
    let personal = request
        .job
        .as_ref()
        .map_or(request.tool.personal, |job| job.personal);
    let keep = if personal { KEEP_PERSONAL } else { KEEP_OTHER };
    table::Model {
        id,
        workspace_id: Uuid::nil(),
        tool: request.tool.id.clone(),
        job: request.tool.does.clone(),
        service: request.provider.id.clone(),
        key: whose_key(request).to_owned(),
        started_by,
        state: WORKING.to_owned(),
        input: Value::Object(request.input.clone()),
        result: None,
        rows: None,
        total: None,
        next: None,
        raw: None,
        cost_usd: None,
        cost: json!([]),
        calls: 0,
        work: None,
        error_code: None,
        error: None,
        personal,
        started_at: now,
        finished_at: None,
        keep_until: now + keep,
        tried: json!([]),
        next_tools: json!([]),
        left_out: json!([]),
        not_kept: json!([]),
        most_usd: None,
        held_usd: None,
        request_key: None,
        project_id: None,
        what_for: None,
        writes: 0,
        is_asking: false,
        asked_at: None,
        work_until: None,
        person_gone: false,
    }
}

/// Whose key a call uses, as the history shows it.
fn whose_key(request: &RunRequest) -> &'static str {
    if request.keys.is_empty() {
        "none"
    } else {
        "own"
    }
}

/// The fields of the input that a tool does not take.
pub(crate) fn left_out(tool: &Tool, input: &Map<String, Value>) -> Value {
    let names = input
        .keys()
        .filter(|name| !tool.input.properties.contains(name));
    Value::Array(names.cloned().map(Value::String).collect())
}

/// Goes on with the next tool of a run of a job that ended in a miss, or in a failure after which the service took
/// nothing. A run whose outcome is unknown ends here, unless the call was free: the service may have been paid. Answers
/// whether the run goes on.
pub(crate) fn move_on(run: &mut table::Model, was_free: bool) -> bool {
    let code = run.error_code.as_deref().unwrap_or_default();
    let ends = ENDS_A_JOB.contains(&code) || (has_unknown_outcome(run) && !was_free);
    let can_go_on = run.state == "nothing" || (run.state == "failed" && !ends);
    let next = next_tools(run);
    if !can_go_on || next.is_empty() {
        run.next_tools = json!([]);
        return false;
    }
    let mut tried = tries(run);
    tried.push(this_try(run, &tried));
    run.tried = json!(tried);
    take(run, next);
    true
}

/// Leaves the present tool of a run unasked, with why, and takes the next one. When none is left the run ends: as the
/// last tool it asked left it, or with this reason when it asked none. Answers whether the run goes on.
pub(crate) fn pass_over(run: &mut table::Model, why: &CallError, now: OffsetDateTime) -> bool {
    let next = next_tools(run);
    let mut tried = tries(run);
    let last_asked = tried.iter().rposition(|one| one.state != SKIPPED);
    if next.is_empty() && last_asked.is_none() {
        fail(run, why, now);
        return false;
    }
    tried.push(Try {
        tool: run.tool.clone(),
        state: SKIPPED.to_owned(),
        reason: Some(sentence_of(why)),
        ..Try::default()
    });
    if let Some(last) = last_asked.filter(|_| next.is_empty()) {
        let last = tried.remove(last);
        service_of(&last.tool).clone_into(&mut run.service);
        run.tool = last.tool;
        run.state = last.state;
        run.error_code = last.code;
        run.error = last.reason;
        run.finished_at = Some(now);
    }
    run.tried = json!(tried);
    if next.is_empty() {
        return false;
    }
    take(run, next);
    true
}

/// Takes the first of these tools as the present one of the run. It was not asked yet, so nothing is held for it.
fn take(run: &mut table::Model, mut tools: Vec<String>) {
    run.tool = tools.remove(0);
    service_of(&run.tool).clone_into(&mut run.service);
    run.next_tools = json!(tools);
    WORKING.clone_into(&mut run.state);
    run.result = None;
    run.rows = None;
    run.total = None;
    run.next = None;
    run.raw = None;
    run.work = None;
    run.work_until = None;
    run.error_code = None;
    run.error = None;
    run.held_usd = None;
    run.finished_at = None;
}

fn next_tools(run: &table::Model) -> Vec<String> {
    serde_json::from_value(run.next_tools.clone()).unwrap_or_default()
}

fn tries(run: &table::Model) -> Vec<Try> {
    serde_json::from_value(run.tried.clone()).unwrap_or_default()
}

/// The service of a tool, which its name begins with.
fn service_of(tool: &str) -> &str {
    tool.split_once('.').map_or(tool, |(service, _)| service)
}

/// Whether a call that can cost this much keeps the run within its highest price. A price nobody knows does not.
fn is_within(run: &table::Model, most: Option<f64>) -> bool {
    let Some(highest) = run.most_usd else {
        return true;
    };
    let spent = run.cost_usd.unwrap_or_default();
    most.is_some_and(|most| is_at_most(spent + most, highest))
}

/// Whether a sum of prices is no more than another one.
pub(crate) fn is_at_most(sum: f64, highest: f64) -> bool {
    sum <= highest + SMALLEST_PRICE
}

/// Whether the present call of a run costs nothing for certain and changes nothing at the service.
fn is_free(run: &table::Model, tool: &Tool) -> bool {
    run.held_usd == Some(0.0) && tool.effect == Effect::Read
}

/// The tool a run has just asked, with what it cost on its own.
fn this_try(run: &table::Model, before: &[Try]) -> Try {
    let spent_before: f64 = before.iter().filter_map(|one| one.cost_usd).sum();
    let calls_before: i32 = before.iter().map(|one| one.calls).sum();
    Try {
        tool: run.tool.clone(),
        state: run.state.clone(),
        code: run.error_code.clone(),
        reason: run.error.clone(),
        cost_usd: run.cost_usd.map(|usd| usd - spent_before),
        calls: run.calls - calls_before,
    }
}

/// Whether it is not known, after this code, if the service did the work.
pub(crate) fn is_unknown(code: &str) -> bool {
    !NOTHING_WAS_TAKEN.contains(&code)
}

/// Whether a run ended without anybody knowing if the service did the work.
pub(crate) fn has_unknown_outcome(run: &table::Model) -> bool {
    run.error_code.as_deref().is_some_and(is_unknown)
}

/// A run that ended lets go of what it held against the budgets, unless whether the service did the work is not known:
/// then the most it could have cost stays counted.
fn release(run: &mut table::Model) {
    if !is_working(run) && !has_unknown_outcome(run) {
        run.held_usd = None;
    }
}

/// When the caller of a run stops waiting.
fn deadline(longest_seconds: u64, now: OffsetDateTime) -> OffsetDateTime {
    let longest = i64::try_from(longest_seconds).unwrap_or(i64::MAX);
    now + Duration::seconds(longest) + SPARE
}

/// Whether a run is still going on.
pub(crate) fn is_working(run: &table::Model) -> bool {
    run.state == WORKING
}

/// How far a run is.
pub(crate) fn state_of(run: &table::Model) -> RunState {
    match run.state.as_str() {
        "found" => RunState::Found,
        "nothing" => RunState::Nothing,
        "failed" => RunState::Failed,
        ERASED => RunState::Erased,
        _ => RunState::Working,
    }
}

/// The request of a run again, from the catalog of today and the input it was given.
fn request_again(
    (catalog, connected, rates): (&Catalog, &Connected, &Rates),
    run: &table::Model,
) -> Option<RunRequest> {
    let tool = catalog.tools.get(&run.tool)?;
    let input: Map<String, Value> = serde_json::from_value(run.input.clone()).ok()?;
    let known = tool.input.only_known(&input);
    let mut request = request_of((catalog, connected), tool, known, rates).ok()?;
    request.place = Place::First;
    Some(request)
}

/// Puts what a call answered on its run. Long work keeps the run going with the name of the work, and the pause before
/// the next question is given back.
fn settle(run: &mut table::Model, answer: Answer<RunAnswer>, now: OffsetDateTime) -> Option<u64> {
    run.is_asking = false;
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => {
            fail(run, &error, now);
            return None;
        }
    };
    run.calls = run
        .calls
        .saturating_add(i32::try_from(answer.calls).unwrap_or(i32::MAX));
    match answer.outcome {
        Outcome::Working {
            work,
            pause_seconds,
        } => {
            add_cost(run, &answer.cost);
            run.work = Some(work);
            return Some(pause_seconds.max(1));
        }
        Outcome::Found(found) => {
            "found".clone_into(&mut run.state);
            let not_kept = not_kept(run);
            let result = found.job.map(|job| without_fields(job, &not_kept));
            run.result = result.map(writable);
            run.rows = found.rows.and_then(|rows| i64::try_from(rows).ok());
            run.total = found.total.map(writable);
            let next = found.next.and_then(|next| serde_json::to_value(next).ok());
            run.next = next.map(writable);
            let keeps_raw = run.key == "own" && not_kept.is_empty();
            run.raw = found.raw.filter(|_| keeps_raw).map(writable);
        }
        Outcome::Nothing => "nothing".clone_into(&mut run.state),
    }
    // An answer whose price is not known counts as the most the call could cost.
    let usd = answer.cost.usd.or(run.held_usd);
    add_cost(run, &Cost { usd, ..answer.cost });
    run.finished_at = Some(now);
    None
}

/// The fields of the answer that whoever asked for the run does not want.
fn not_kept(run: &table::Model) -> BTreeSet<String> {
    let names = run.not_kept.as_array().into_iter().flatten();
    names.filter_map(Value::as_str).map(str::to_owned).collect()
}

/// Ends a run that failed, with the sentence a person reads.
fn fail(run: &mut table::Model, error: &CallError, now: OffsetDateTime) {
    "failed".clone_into(&mut run.state);
    run.error_code = Some(error.code.to_string());
    run.error = Some(without_zero(&sentence_of(error)));
    run.finished_at = Some(now);
}

/// Ends a run whose present tool is not asked, and whose next ones are not asked either.
fn stop(run: &mut table::Model, error: &CallError, now: OffsetDateTime) {
    run.next_tools = json!([]);
    fail(run, error, now);
}

/// The same value without the zero character, which the database takes in no text. An answer that holds one would be
/// lost otherwise.
fn writable(value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(without_zero(&text)),
        Value::Array(items) => Value::Array(items.into_iter().map(writable).collect()),
        Value::Object(members) => {
            let members = members.into_iter();
            let members = members.map(|(name, value)| (without_zero(&name), writable(value)));
            Value::Object(members.collect())
        }
        other => other,
    }
}

fn without_zero(text: &str) -> String {
    text.replace('\0', "")
}

fn add_cost(run: &mut table::Model, cost: &Cost) {
    let mut amounts: Vec<Value> = run.cost.as_array().cloned().unwrap_or_default();
    for amount in &cost.amounts {
        amounts.push(json!({ "amount": amount.amount, "unit": amount.unit }));
    }
    for money in &cost.own {
        amounts.push(json!({ "amount": money.amount, "unit": money.currency.code() }));
    }
    run.cost = Value::Array(amounts);
    if let Some(usd) = cost.usd {
        run.cost_usd = Some(run.cost_usd.unwrap_or_default() + usd);
    }
}

fn sentence_of(error: &CallError) -> String {
    let said = error.person.as_deref().filter(|said| !said.is_empty());
    let sentence = match error.code.as_ref() {
        KEY_REFUSED => "The service refused the key.",
        OUT_OF_CREDIT => "The account at the service has no credit left.",
        TOO_MANY_REQUESTS => "The service takes no more calls for now. Try again later.",
        BUSY => "The service is busy. Try again later.",
        NOT_REACHED => "The service could not be reached. Try again later.",
        INPUT_REFUSED => "The service refused the input.",
        REFUSED => {
            "Pinler did not send this call: it would have left the addresses of the service."
        }
        BROKEN_ANSWER => {
            "The answer of the service could not be read. The service may have counted the call, so the run was not tried again."
        }
        PROVIDER_FAILED => "The service failed to answer.",
        WORK_FAILED => "The service says that its work failed.",
        OUTCOME_UNKNOWN | CallError::ANSWER_LOST => {
            "The service did not answer in time. It may have done the work, so the run was not tried again."
        }
        _ => return said.unwrap_or("The tool could not run.").to_owned(),
    };
    match said {
        Some(said) => format!("{sentence} It said: {said}"),
        None => sentence.to_owned(),
    }
}
