// SPDX-License-Identifier: Apache-2.0
//! Running a recipe: its steps in turn, each once or once for each item of a list, every call a run of a tool that is
//! kept in the history like any other. Taking the items of a list, removing doubles, joining and counting is done here
//! by code. A run writes where it stands before each call, so after a restart it reads the call it waited for and goes
//! on; no call is made twice. When it is not known whether a service did the work of a call that can have cost
//! something, the recipe ends there, and that price is counted.

pub(crate) mod table;

use std::collections::BTreeSet;
use std::time::Duration;

use ever_pinler_catalog_api::{Catalog, Rates, Recipe, Step, Tool};
use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_tool_template::{Budget, Expression, OnWrongType, Shape};
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use crate::budgets;
use crate::connections::{self, Connected};
use crate::job_start::{Choice, Terms, askable, cheapest_first, offer_of};
use crate::library::Library;
use crate::operations::request_of;
use crate::people;
use crate::rates;
use crate::recipe_operations::{MOST_ITEMS, SAMPLE_ITEMS};
use crate::runs::calls::while_waited_for;
use crate::runs::job::to_erase_at;
use crate::runs::{self, has_unknown_outcome, is_working, left_out};
use table::{ActiveModel, Column, Entity, Model};

const RUN_RECIPE: JobKind = JobKind::from_static("run-recipe");
const WORKING: &str = "working";
/// How long one job goes on with a recipe before it leaves the rest to the next one.
const ONE_GO: time::Duration = time::Duration::seconds(60);
/// How long a recipe waits before it looks again at a run that goes on in the background.
const LOOK_AGAIN: time::Duration = time::Duration::seconds(10);
/// A run that is still going after this long is taken as stopped. Every run ends by itself before: long work takes a day
/// at most.
const GIVE_UP: time::Duration = time::Duration::hours(25);
/// How long one job may take: the calls it goes on with, the last one, and writing its answer while the database is away.
const LONGEST_JOB: Duration = Duration::from_mins(20);
/// How long a recipe waits after a job that could not go on, and for how long it is tried again in all.
const TRY_AGAIN: time::Duration = time::Duration::minutes(10);
const TRY_FOR: time::Duration = time::Duration::days(3);
/// How long a run of a recipe is kept: as long as the runs of tools about people.
const KEEP: time::Duration = time::Duration::days(30);

/// The kind of job that moves a recipe on.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(RUN_RECIPE, RunRecipe).limit(LONGEST_JOB)
}

/// The job that moves a run of a recipe on, now or at a moment.
pub(crate) fn to_run(run: &Model, at: OffsetDateTime) -> NewJob {
    NewJob::about(RUN_RECIPE, run.id).at(at)
}

/// The row of a run of a recipe that starts now.
pub(crate) fn begun(
    id: Uuid,
    recipe: &Recipe,
    input: Map<String, Value>,
    sample: bool,
    most_usd: Option<f64>,
    started_by: String,
    now: OffsetDateTime,
) -> Model {
    Model {
        id,
        workspace_id: Uuid::nil(),
        recipe: recipe.id.clone(),
        input: Value::Object(input),
        sample,
        state: WORKING.to_owned(),
        step: 0,
        item: 0,
        steps: json!({}),
        waiting: None,
        runs: json!([]),
        calls: 0,
        cost_usd: 0.0,
        most_usd,
        result: None,
        notes: json!([]),
        error: None,
        started_by,
        started_at: now,
        finished_at: None,
        keep_until: now + KEEP,
    }
}

/// The job that erases this run once its time is over.
pub(crate) fn to_erase(run: &Model) -> NewJob {
    to_erase_at(run.workspace_id, run.keep_until)
}

fn own(txn: &TenantTxn) -> Select<Entity> {
    let workspace = txn.scope().workspace().uuid();
    Entity::find().filter(Column::WorkspaceId.eq(workspace))
}

/// Writes a new run of the workspace.
pub(crate) async fn add(txn: &TenantTxn, mut run: Model) -> Result<Model, DbErr> {
    run.workspace_id = txn.scope().workspace().uuid();
    ActiveModel::from(run).insert(txn.conn()).await
}

/// A run of the workspace.
pub(crate) async fn find(txn: &TenantTxn, id: Uuid) -> Result<Option<Model>, DbErr> {
    own(txn).filter(Column::Id.eq(id)).one(txn.conn()).await
}

/// The runs of the workspace, the newest first.
pub(crate) async fn list(txn: &TenantTxn, limit: u64, offset: u64) -> Result<Vec<Model>, DbErr> {
    let newest = own(txn)
        .order_by_desc(Column::StartedAt)
        .order_by_desc(Column::Id);
    newest.limit(limit).offset(offset).all(txn.conn()).await
}

/// Writes what changed on a run of the workspace.
pub(crate) async fn save(txn: &TenantTxn, run: Model) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    if run.workspace_id != workspace {
        return Ok(());
    }
    let id = run.id;
    Entity::update_many()
        .set(ActiveModel::from(run).reset_all())
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::Id.eq(id))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Whether the time to be kept is over for a run of the workspace.
pub(crate) async fn has_ended(txn: &TenantTxn, now: OffsetDateTime) -> Result<bool, DbErr> {
    let ended = own(txn).filter(Column::KeepUntil.lte(now));
    Ok(ended.count(txn.conn()).await? > 0)
}

/// Erases the runs of the workspace whose time to be kept is over.
pub(crate) async fn erase_ended(txn: &TenantTxn, now: OffsetDateTime) -> Result<u64, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let ended = Entity::delete_many()
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::KeepUntil.lte(now));
    Ok(ended.exec(txn.conn()).await?.rows_affected)
}

/// What a step went over and what each item gave.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Record {
    each: bool,
    items: Option<Vec<Value>>,
    results: Vec<Value>,
}

/// What comes after one move.
enum Next {
    Again,
    Wait,
    Ended,
}

/// What every move of one run needs.
struct Turn<'a> {
    cx: &'a ModuleContext,
    scope: &'a TenantScope,
    workspace: &'a Workspace,
    catalog: &'a Catalog,
    rates: &'a Rates,
    recipe: &'a Recipe,
    /// Whether people search is on in the workspace, as it was when this turn began.
    people_on: bool,
    /// The connections of the workspace, as they were when this turn began.
    connected: &'a Connected,
}

async fn advance(turn: &Turn<'_>, run: &mut Model) -> Result<Next, DbErr> {
    let at = usize::try_from(run.step).unwrap_or(usize::MAX);
    let Some(step) = turn.recipe.steps.get(at) else {
        finish(turn.recipe, run, turn.cx.now());
        return Ok(Next::Ended);
    };
    if let Some(waited) = run.waiting {
        return take_waited(turn, step, run, waited).await;
    }
    let mut record = record_of(run, &step.id);
    let Some(items) = record.items.clone() else {
        let scope = scope_of(turn.recipe, run);
        record.each = step.each.is_some();
        record.items = Some(if holds(step.when.as_deref(), &scope) {
            items_of(step, &scope, run.sample)
        } else {
            Vec::new()
        });
        set_record(run, &step.id, &record);
        return Ok(Next::Again);
    };
    let item = usize::try_from(run.item).ok().and_then(|at| items.get(at));
    let Some(item) = item else {
        run.step += 1;
        run.item = 0;
        return Ok(Next::Again);
    };
    let input = input_of(step, &scope_of(turn.recipe, run), item);
    start(turn, step, run, input).await
}

/// Starts the run of a tool for one item, and writes that the recipe waits for it before the call goes out.
async fn start<'a>(
    turn: &Turn<'a>,
    step: &'a Step,
    run: &mut Model,
    input: Map<String, Value>,
) -> Result<Next, DbErr> {
    let cx = turn.cx;
    if !turn.people_on && people::is_personal_step(turn.catalog, step) {
        return Ok(missed(step, run, people::STEP_LEFT_OUT));
    }
    let tools = tools_for(turn, step, &input).await;
    let Some((first, rest)) = tools.split_first() else {
        return Ok(missed(
            step,
            run,
            "no tool that runs without a key takes its input",
        ));
    };
    let first = first.tool;
    let known = first.input.only_known(&input);
    let Ok(request) = request_of((turn.catalog, turn.connected), first, known, turn.rates) else {
        return Ok(missed(step, run, "its input does not fit its tool"));
    };
    let mut child = runs::begun(cx.ids().next(), &request, run.started_by.clone(), cx.now());
    if step.job.is_some() {
        child.job.clone_from(&step.job);
        child.input = Value::Object(input.clone());
        child.left_out = left_out(first, &input);
        let next = rest.iter().map(|choice| &choice.tool.id);
        child.next_tools = json!(next.collect::<Vec<_>>());
    }
    // What is left of the price the plan named. A recipe without a known price has no such limit.
    child.most_usd = run.most_usd.map(|most| most - run.cost_usd);
    child.held_usd = offer_of(&tools, child.most_usd).most_usd;
    let txn = cx.txn(turn.scope).await?;
    let asked = budgets::Asked::new(&child.started_by, child.held_usd);
    if budgets::check(&txn, &asked, cx.now()).await?.is_err() {
        txn.rollback().await?;
        return Ok(missed(step, run, "its call could pass a budget"));
    }
    let child = runs::store::add(&txn, child).await?;
    cx.jobs().add(&txn, runs::job::to_erase(&child)).await?;
    let longest = runs::LONGEST_WAIT_SECONDS;
    cx.jobs()
        .add(&txn, runs::job::to_end_if_lost(&child, longest))
        .await?;
    run.waiting = Some(child.id);
    let mut made: Vec<Value> = run.runs.as_array().cloned().unwrap_or_default();
    made.push(json!(child.id));
    run.runs = Value::Array(made);
    save(&txn, run.clone()).await?;
    txn.commit().await?;
    let child = while_waited_for(cx, turn.workspace, child).await?;
    if is_working(&child) {
        return Ok(Next::Wait);
    }
    Ok(took(step, run, &child))
}

async fn take_waited(
    turn: &Turn<'_>,
    step: &Step,
    run: &mut Model,
    waited: Uuid,
) -> Result<Next, DbErr> {
    let txn = turn.cx.txn(turn.scope).await?;
    let child = runs::store::find(&txn, waited).await?;
    txn.rollback().await?;
    let Some(child) = child else {
        run.waiting = None;
        return Ok(missed(step, run, "its run was erased"));
    };
    if is_working(&child) && turn.cx.now() - child.started_at < GIVE_UP {
        return Ok(Next::Wait);
    }
    Ok(took(step, run, &child))
}

/// Writes what the run of a tool gave for the present item, and moves to the next item.
fn took(step: &Step, run: &mut Model, child: &runs::table::Model) -> Next {
    run.waiting = None;
    run.calls = run.calls.saturating_add(child.calls);
    run.cost_usd += child.cost_usd.unwrap_or_default();
    let is_lost = is_working(child) || has_unknown_outcome(child);
    match child.state.as_str() {
        "found" => keep_result(step, run, child.result.clone().unwrap_or_default()),
        "nothing" => keep_result(step, run, Value::Null),
        _ if is_lost && child.held_usd != Some(0.0) => {
            // Nobody knows whether it was paid, so what it can have cost counts, and nothing else is paid after it.
            run.cost_usd += child.held_usd.unwrap_or_default();
            end(step, run, &why_not(child))
        }
        _ => missed(step, run, &why_not(child)),
    }
}

fn why_not(child: &runs::table::Model) -> String {
    let why = child.error.clone();
    why.unwrap_or_else(|| "it did not end".to_owned())
}

fn keep_result(step: &Step, run: &mut Model, result: Value) -> Next {
    let mut record = record_of(run, &step.id);
    record.results.push(result);
    set_record(run, &step.id, &record);
    run.item += 1;
    Next::Again
}

/// An item whose call failed or could not be made: a step that may fail goes on, any other ends the recipe.
fn missed(step: &Step, run: &mut Model, why: &str) -> Next {
    if step.optional {
        note(run, &format!("{}: {why}", title_of(step)));
        return keep_result(step, run, Value::Null);
    }
    end(step, run, why)
}

/// Ends the recipe at this step.
fn end(step: &Step, run: &mut Model, why: &str) -> Next {
    "failed".clone_into(&mut run.state);
    run.error = Some(format!("The step {} failed: {why}", title_of(step)));
    Next::Ended
}

fn title_of(step: &Step) -> &str {
    if step.title.is_empty() {
        &step.id
    } else {
        &step.title
    }
}

fn note(run: &mut Model, sentence: &str) {
    let mut notes: Vec<Value> = run.notes.as_array().cloned().unwrap_or_default();
    if !notes.contains(&json!(sentence)) {
        notes.push(json!(sentence));
    }
    run.notes = Value::Array(notes);
}

/// The tools a step asks in turn: the one it names, or for its job the tools without a key that take its input, the
/// cheapest for this input first.
async fn tools_for<'a>(
    turn: &Turn<'a>,
    step: &'a Step,
    input: &Map<String, Value>,
) -> Vec<Choice<'a>> {
    let catalog = turn.catalog;
    let candidates: Vec<&Tool> = if let Some(named) = &step.tool {
        catalog.tools.get(named).into_iter().collect()
    } else {
        let job = step.job.as_deref().unwrap_or_default();
        catalog.tools_for(job).collect()
    };
    let terms = Terms {
        input,
        most_usd: None,
        people_on: turn.people_on,
    };
    let place = (turn.scope, turn.workspace);
    let services = (catalog, turn.connected, turn.rates);
    let mut tools = askable(turn.cx, place, services, candidates, &terms).await;
    cheapest_first(&mut tools);
    tools
}

fn record_of(run: &Model, step: &str) -> Record {
    let record = run.steps.get(step).cloned().unwrap_or_default();
    serde_json::from_value(record).unwrap_or_default()
}

fn set_record(run: &mut Model, step: &str, record: &Record) {
    if let Some(steps) = run.steps.as_object_mut() {
        steps.insert(
            step.to_owned(),
            serde_json::to_value(record).unwrap_or_default(),
        );
    }
}

/// What a step gave, as later steps and the result read it: `{ rows: [...] }` for a list, `{ one: {...} }` for one.
fn view_of(record: &Record) -> Value {
    let found = record.results.iter().filter(|result| !result.is_null());
    if !record.each {
        return match record.results.first() {
            Some(Value::Array(rows)) => json!({ "rows": rows }),
            Some(Value::Null) | None => json!({}),
            Some(one) => json!({ "one": one }),
        };
    }
    let mut rows = Vec::new();
    for result in found {
        match result {
            Value::Array(more) => rows.extend(more.iter().cloned()),
            one => rows.push(one.clone()),
        }
    }
    json!({ "rows": rows })
}

/// The input of the recipe and what every step gave so far.
fn scope_of(recipe: &Recipe, run: &Model) -> Value {
    let mut scope = Map::new();
    scope.insert("input".to_owned(), run.input.clone());
    for step in &recipe.steps {
        if run.steps.get(&step.id).is_some() {
            scope.insert(step.id.clone(), view_of(&record_of(run, &step.id)));
        }
    }
    Value::Object(scope)
}

fn ask(text: &str, scope: &Value) -> Value {
    let expression = Expression::read(text).ok();
    let answer = expression.and_then(|expression| expression.ask(scope, &Budget::default()).ok());
    answer.unwrap_or_default()
}

/// Whether a step runs: always without a condition, else when its condition gives something.
fn holds(when: Option<&str>, scope: &Value) -> bool {
    when.is_none_or(|when| match ask(when, scope) {
        Value::Null | Value::Bool(false) => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::Object(members) => !members.is_empty(),
        Value::Bool(true) | Value::Number(_) => true,
    })
}

/// The items a step runs over, each once, at most as many as it allows: one empty item for a step that runs once.
fn items_of(step: &Step, scope: &Value, sample: bool) -> Vec<Value> {
    let Some(each) = &step.each else {
        return vec![Value::Null];
    };
    let listed = match ask(each, scope) {
        Value::Array(items) => items,
        _ => Vec::new(),
    };
    let most = step.most.unwrap_or(MOST_ITEMS);
    let most = if sample { most.min(SAMPLE_ITEMS) } else { most };
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let mut seen = BTreeSet::new();
    let mut items: Vec<Value> = Vec::new();
    for item in listed {
        if items.len() >= most {
            break;
        }
        if seen.insert(item.to_string()) {
            items.push(item);
        }
    }
    items
}

/// The input of one call: each value of the step, filled from the scope and the item. A value without an answer is left out.
pub(crate) fn input_of(step: &Step, scope: &Value, item: &Value) -> Map<String, Value> {
    let mut scope = scope.clone();
    if let Some(members) = scope.as_object_mut() {
        members.insert("item".to_owned(), item.clone());
    }
    let budget = Budget::default();
    let mut input = Map::new();
    for (name, value) in step.with.iter() {
        let shape = Shape::of_request(value);
        let made = shape.and_then(|shape| shape.make(&scope, OnWrongType::Skip, &budget));
        if let Ok(Some(made)) = made {
            input.insert(name.to_owned(), made);
        }
    }
    input
}

/// The result: the rows the recipe names, what its `each` steps gave beside each row, each row once by its key.
fn finish(recipe: &Recipe, run: &mut Model, now: OffsetDateTime) {
    let scope = scope_of(recipe, run);
    let mut rows = match ask(&recipe.result.rows, &scope) {
        Value::Array(rows) => rows,
        Value::Null => Vec::new(),
        one => vec![one],
    };
    for (name, step) in recipe.result.join.iter() {
        let record = record_of(run, step);
        let items = record.items.unwrap_or_default();
        for row in &mut rows {
            let at = items.iter().position(|item| item == row);
            let beside = at
                .and_then(|at| record.results.get(at))
                .cloned()
                .unwrap_or_default();
            if let Some(members) = row.as_object_mut() {
                members.insert(name.to_owned(), beside);
            }
        }
    }
    if !recipe.result.key.is_empty() {
        let mut seen = BTreeSet::new();
        rows.retain(|row| {
            let key: Vec<&Value> = recipe
                .result
                .key
                .iter()
                .map(|name| row.get(name).unwrap_or(&Value::Null))
                .collect();
            seen.insert(json!(key).to_string())
        });
    }
    for step in &recipe.steps {
        let record = record_of(run, &step.id);
        let misses = record
            .results
            .iter()
            .filter(|result| result.is_null())
            .count();
        if record.each && misses > 0 {
            let of = record.results.len();
            let sentence = format!("{}: nothing for {misses} of {of}.", title_of(step));
            note(run, &sentence);
        }
    }
    run.result = Some(Value::Array(rows));
    "done".clone_into(&mut run.state);
    run.finished_at = Some(now);
}

struct RunRecipe;

#[async_trait]
impl JobHandler<ModuleContext> for RunRecipe {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let scope = job.scope()?;
        let txn = cx.txn(&scope).await?;
        let run = find(&txn, job.record()?).await?;
        txn.rollback().await?;
        let Some(mut run) = run.filter(|run| run.state == WORKING) else {
            return Ok(());
        };
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let library = Library::for_scope(cx, &scope).await?;
        let Some(recipe) = library.catalog.recipes.get(&run.recipe) else {
            "failed".clone_into(&mut run.state);
            run.error = Some("The recipe is not in the catalog any more.".to_owned());
            run.finished_at = Some(cx.now());
            keep(cx, &scope, &run, None).await?;
            return Ok(());
        };
        let rates = rates::today(cx).await;
        let people_on = people::is_on(cx, &scope).await?;
        let connected = connections::of_scope(cx, &scope).await?;
        let turn = Turn {
            cx,
            scope: &scope,
            workspace: &workspace,
            catalog: &library.catalog,
            rates: &rates,
            recipe,
            people_on,
            connected: &connected,
        };
        let began = cx.now();
        loop {
            match Box::pin(advance(&turn, &mut run)).await? {
                Next::Again if cx.now() - began < ONE_GO => {}
                Next::Again => return Ok(keep(cx, &scope, &run, Some(cx.now())).await?),
                Next::Wait => return Ok(keep(cx, &scope, &run, Some(cx.now() + LOOK_AGAIN)).await?),
                Next::Ended => {
                    if run.finished_at.is_none() {
                        run.finished_at = Some(cx.now());
                    }
                    return Ok(keep(cx, &scope, &run, None).await?);
                }
            }
        }
    }

    /// A job that could not go on leaves the recipe where it stands, and a later one goes on from there.
    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let scope = job.scope()?;
        let txn = cx.txn(&scope).await?;
        let run = find(&txn, job.record()?).await?;
        txn.rollback().await?;
        let Some(mut run) = run.filter(|run| run.state == WORKING) else {
            return Ok(());
        };
        let now = cx.now();
        if now - run.started_at < TRY_FOR {
            return Ok(keep(cx, &scope, &run, Some(now + TRY_AGAIN)).await?);
        }
        "failed".clone_into(&mut run.state);
        run.error = Some("The recipe could not go on. Run it again.".to_owned());
        run.finished_at = Some(now);
        Ok(keep(cx, &scope, &run, None).await?)
    }
}

/// Writes the run, with the job that moves it on next when it goes on.
async fn keep(
    cx: &ModuleContext,
    scope: &TenantScope,
    run: &Model,
    next: Option<OffsetDateTime>,
) -> Result<(), DbErr> {
    let txn = cx.txn(scope).await?;
    save(&txn, run.clone()).await?;
    if let Some(at) = next {
        cx.jobs().add(&txn, to_run(run, at)).await?;
    }
    txn.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_items_of_a_list_are_taken_once_and_the_rows_joined_by_code() {
        let step: Step = serde_json::from_value(json!({
            "id": "emails", "title": "", "job": "people.email.find", "each": "companies.rows[?domain]", "most": 2,
            "with": { "domain": "${item.domain}", "fullName": "${input.person}", "limit": 5 }
        }))
        .expect("a step");
        let roe = json!({ "name": "Roe", "domain": "roe.test" });
        let scope = json!({
            "input": { "person": "Jane Roe" },
            "companies": { "rows": [roe, { "name": "Doe" }, roe, { "name": "Poe", "domain": "poe.test" }, { "domain": "x.test" }] }
        });
        let items = items_of(&step, &scope, false);
        assert_eq!(
            items,
            [roe.clone(), json!({ "name": "Poe", "domain": "poe.test" })]
        );
        let input = input_of(&step, &scope, &items[0]);
        let expected = json!({ "domain": "roe.test", "fullName": "Jane Roe", "limit": 5 });
        assert_eq!(Value::Object(input), expected);
        assert!(holds(Some("input.person"), &scope));
        assert!(!holds(Some("input.missing"), &scope));
    }

    #[test]
    fn a_value_of_a_step_may_be_worked_out_from_its_scope() {
        let step: Step = serde_json::from_value(json!({
            "id": "themes", "title": "", "job": "review.themes",
            "with": {
                "reviews": { "$from": "reviews.rows[?text].text" },
                "domain": { "$from": "item.website", "$as": "domain" },
                "filter": { "site": "${input.site}", "missing": "${input.none}" },
                "sort": "newest", "limit": 5, "dropped": "${input.none}"
            }
        }))
        .expect("a step");
        let scope = json!({
            "input": { "site": "trustpilot" },
            "reviews": { "rows": [{ "text": "Kind staff" }, { "stars": 2 }, { "text": "Slow" }] }
        });
        let item = json!({ "website": "https://www.roe.example.com/contact" });
        let input = input_of(&step, &scope, &item);
        let expected = json!({
            "reviews": ["Kind staff", "Slow"],
            "domain": "roe.example.com",
            "filter": { "site": "trustpilot" },
            "sort": "newest",
            "limit": 5
        });
        assert_eq!(Value::Object(input), expected);
    }
}
