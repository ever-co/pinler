// SPDX-License-Identifier: Apache-2.0
//! Asking one slot: the engine of the slot is asked the prompt of the slot, from its market, and the answer is kept as
//! it came, with its searches, extras and links, waiting for its reading. A slot whose engine is off, whose route
//! rests after failures, whose plugin cannot be reached, whose project is paused, or that would pass a ceiling of the
//! workspace is skipped with its reason before any supplier is called; a question is never asked twice. A scheduled slot of a route with a slow
//! mode is asked through it: the plugin gives a ticket, and the answer is collected later by its own job, for up to a
//! day.

use std::borrow::Cow;
use std::collections::HashMap;
use std::time::Duration;

use ever_pinler_answer_engine_api::{
    Asked, Collected, EngineAnswer, Market, Mode, Question, Route, Ticket, checked_answer,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob, RetrySchedule};
use ever_pinler_module_api::ModuleContext;
use sea_orm::EntityTrait;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::caps::day_of;
use crate::domain::ceilings::Budget;
use crate::domain::ceilings::REST;
use crate::domain::month::Month;
use crate::domain::sampled::{Outcome, kept};
use crate::domain::schedule::{LEAD, cycle, grace, retry_at};
use crate::engines::{Asking, answer_engines};
use crate::events::{CeilingReached, EngineLate};
use crate::following::where_wrapped_links_lead;
use crate::pausing::is_paused;
use crate::reading::read_soon;
use crate::settings::{Ceiling, Prices, PromptCap};
use crate::store::answers::{Arrived, Origin, keep};
use crate::store::budget::{budget, came_back, failed_attempt};
use crate::store::companies::{a_model_reads, brand_row};
use crate::store::deletions::{LateCost, count_late};
use crate::store::engines::{set_late, tell_ceiling};
use crate::store::pauses::paused_since;
use crate::store::slots::{self, SlotEnd};
use crate::summarising::count_again;
use crate::tables::answers::slot;
use crate::tables::kinds::{Mode as SlotMode, SkipReason, SlotState};
use crate::tables::setup::{engine, prompt};

pub(crate) const SAMPLE: JobKind = JobKind::from_static("sample-answer");
pub(crate) const COLLECT: JobKind = JobKind::from_static("collect-answer");
/// How long a slow answer is waited for after its question.
const LONGEST_WAIT: time::Duration = time::Duration::DAY;
/// Collecting spends nothing, so it is tried again.
const COLLECT_PAUSES: [Duration; 3] = [
    Duration::from_mins(1),
    Duration::from_mins(5),
    Duration::from_mins(15),
];
/// An engine that searches the web may take a few minutes.
const LONGEST: Duration = Duration::from_secs(300);
/// A question could be paid twice, so the job asks once.
const NO_PAUSES: [Duration; 0] = [];

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(SAMPLE, Sample)
        .retry(RetrySchedule(Cow::Borrowed(&NO_PAUSES)))
        .limit(LONGEST)
        .spends_money()
        .skipped_while_off()
}

/// The kind of job that collects the answer of a slow question.
pub(crate) fn declared_collect() -> JobDecl<ModuleContext> {
    JobDecl::new(COLLECT, Collect)
        .retry(RetrySchedule(Cow::Borrowed(&COLLECT_PAUSES)))
        .limit(LONGEST)
        .skipped_while_off()
}

/// Queues the collecting of a slow question for when its plugin said to come back.
async fn queue_collect(
    cx: &ModuleContext,
    txn: &TenantTxn,
    slot: Uuid,
    at: OffsetDateTime,
) -> Result<(), DbErr> {
    let job = NewJob::about(COLLECT, slot).key(slot.to_string()).at(at);
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// Queues the job of a slot for when it is due, inside the transaction that planned it.
pub(crate) async fn queue(
    cx: &ModuleContext,
    txn: &TenantTxn,
    slot: Uuid,
    due: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let job = NewJob::about(SAMPLE, slot).key(slot.to_string());
    let from = due - LEAD;
    let job = if from > now { job.at(from) } else { job };
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// How long past the limit of its job a running slot is lost: its worker stopped, and the job did not end it.
const LOST_AFTER: time::Duration = time::Duration::minutes(5);

/// Heals the slots of a project, on every turn of its planning. A slot past its time and grace that never started is
/// late, and one still waiting for another attempt past its cycle fails. A slot that is due gets its job again where the
/// job was lost; one that is there is kept. A running slot past the limit of its job is lost: it fails, as a question is
/// never asked twice, unless it is a slow question within its day, whose answer is collected again.
pub(crate) async fn sweep(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    engines: &[engine::Model],
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    for engine in engines {
        let per_day = u32::try_from(engine.samples_per_day).unwrap_or(1);
        slots::make_late(txn, engine.id, now - grace(per_day), now).await?;
        slots::give_up(txn, engine.id, now - cycle(per_day), now).await?;
    }
    for due in slots::due_by(txn, project, now + LEAD).await? {
        queue(cx, txn, due.id, due.due_at, now).await?;
    }
    let lost = now - time::Duration::try_from(LONGEST).unwrap_or_default() - LOST_AFTER;
    for running in slots::running_since(txn, project, lost).await? {
        let collecting = running.ticket.is_some() && now - running.updated_at < LONGEST_WAIT;
        if collecting {
            queue_collect(cx, txn, running.id, now).await?;
        } else {
            slots::end(txn, running.id, SlotEnd::Failed, None, now).await?;
        }
    }
    watch_lateness(cx, txn, engines, now).await
}

/// Marks each engine of the project late while a slot of it went without an answer past its time and grace since its
/// last answer, and tells it once when it turns late; an answer between two missed slots starts a new time late. An
/// engine that is switched off is never late.
async fn watch_lateness(
    cx: &ModuleContext,
    txn: &TenantTxn,
    engines: &[engine::Model],
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    for engine in engines {
        let per_day = u32::try_from(engine.samples_per_day).unwrap_or(1);
        let missed = if engine.enabled {
            slots::first_missed(txn, engine.id, now - grace(per_day)).await?
        } else {
            None
        };
        if missed == engine.late_since {
            continue;
        }
        set_late(txn, engine.id, missed).await?;
        let Some(since) = missed else {
            continue;
        };
        let late = EngineLate {
            project: engine.project_id,
            engine: engine.id,
            plugin: engine.plugin_id.clone(),
            route: engine.engine_key.clone(),
            since,
        };
        cx.events().emit(txn, &late).await?;
    }
    Ok(())
}

/// Takes back the job of a slot that is no longer wanted.
pub(crate) async fn withdraw(cx: &ModuleContext, txn: &TenantTxn, slot: Uuid) -> Result<(), DbErr> {
    cx.jobs().withdraw(txn, &SAMPLE, slot).await?;
    Ok(())
}

/// What a slot needs before it is asked.
struct Ready {
    slot: slot::Model,
    engine: engine::Model,
    prompt: prompt::Model,
}

impl Ready {
    /// What the question costs where its plugin does not say: what the slot was expected to cost, or a sample of its
    /// engine, which has the judge's reading in it and so is rather too much than too little.
    fn known_price(&self) -> Option<u64> {
        let known = self.slot.price_estimate.or(self.engine.sample_micros);
        known.and_then(|micros| u64::try_from(micros).ok())
    }
}

/// The sample of one slot.
pub(crate) struct Sample;

#[async_trait]
impl JobHandler<ModuleContext> for Sample {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let Some(ready) = ready(cx, &scope, id).await? else {
            return Ok(());
        };
        let project = ready.slot.project_id;
        if is_paused(cx, &scope, project).await? {
            let rests = SlotEnd::Skipped(SkipReason::Paused);
            return finish(cx, &scope, id, rests, None).await;
        }
        if !ready.engine.enabled {
            return finish(
                cx,
                &scope,
                id,
                SlotEnd::Skipped(SkipReason::EngineOff),
                None,
            )
            .await;
        }
        if ready
            .engine
            .paused_until
            .is_some_and(|until| until > cx.now())
        {
            let rests = SlotEnd::Skipped(SkipReason::RoutePaused);
            return finish(cx, &scope, id, rests, None).await;
        }
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let call = cx.call(&workspace);
        let Some((asking, route)) = engine_of(cx, &scope, &call, &ready.engine).await? else {
            return finish(cx, &scope, id, SlotEnd::Skipped(SkipReason::NoKey), None).await;
        };
        let slow = ready.slot.mode == SlotMode::Slow && route.has_slow_mode();
        let question = Question {
            engine: ready.engine.engine_key.clone(),
            prompt: ready.prompt.text.clone(),
            market: Market::new(&ready.slot.country, &ready.slot.language),
            mode: if slow { Mode::Slow } else { Mode::Fast },
        };
        let plan = asking.engine.plan(&call, question.clone()).await;
        let price = plan.ok().map(|plan| plan.price_micros);
        let price = price.or_else(|| ready.known_price());
        let (budget, cost) = budget_of(cx, &scope, &ready, price).await?;
        if !budget.allows(cost) {
            if !budget.money_allows(cost) {
                ceiling_reached(cx, &scope, ready.slot.project_id, &budget).await?;
            }
            let over = SlotEnd::Skipped(SkipReason::Ceiling);
            return finish(cx, &scope, id, over, price).await;
        }
        let asked_at = cx.now();
        let txn = cx.txn(&scope).await?;
        // The project may have been paused since the slot was read.
        let started = paused_since(&txn, project).await?.is_none()
            && slots::start(&txn, id, price, asked_at).await?;
        txn.commit().await?;
        if !started {
            return Ok(());
        }
        let asked = asking.engine.ask(&call, question).await;
        if slow
            && let Ok(Asked::Queued {
                ticket,
                wait_seconds,
            }) = &asked
        {
            let back = cx.now() + time::Duration::seconds(i64::from(*wait_seconds));
            let txn = cx.txn(&scope).await?;
            slots::wait_for(&txn, id, ticket).await?;
            queue_collect(cx, &txn, id, back).await?;
            txn.commit().await?;
            return Ok(());
        }
        let answer = asked.and_then(|asked| answered(&route, asked));
        let came = Came {
            slot: &ready.slot,
            engine: &ready.engine,
            plugin: &asking.plugin,
            asked_at,
            price,
            again: true,
        };
        keep_what_came(cx, &scope, &came, answer).await
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let end = match end {
            JobEnd::Cancelled => SlotEnd::Skipped(SkipReason::ModuleOff),
            JobEnd::Failed { .. } | JobEnd::PastLimit => SlotEnd::Failed,
        };
        finish(cx, &scope, id, end, None).await
    }
}

/// What came back for a slot, and where from.
struct Came<'a> {
    slot: &'a slot::Model,
    engine: &'a engine::Model,
    plugin: &'a str,
    asked_at: OffsetDateTime,
    price: Option<u64>,
    /// A failed attempt may be made again later. A slow question that went out is never asked again.
    again: bool,
}

/// Keeps the answer of a slot and ends it. A failed attempt counts against its route, which rests after five in a row,
/// and the slot is asked again after a growing wait while that stays within its cycle; otherwise it ends failed.
async fn keep_what_came(
    cx: &ModuleContext,
    scope: &TenantScope,
    came: &Came<'_>,
    answer: Answer<EngineAnswer>,
) -> Result<(), JobError> {
    let received_at = cx.now();
    let id = came.slot.id;
    let led = match &answer {
        Ok(answer) => where_wrapped_links_lead(&cx.outbound_for(scope), answer).await,
        Err(_) => HashMap::new(),
    };
    let txn = cx.txn(scope).await?;
    if !slots::is_there(&txn, id).await? {
        // The project was deleted while the engine answered. The answer goes, what it cost still counts.
        let cost = match &answer {
            Ok(answer) => answer.reported_cost_micros.or(came.price),
            Err(error) => failed_price(error, came.price),
        };
        let late = LateCost {
            started_at: came.asked_at,
            expected: came.price.unwrap_or(0),
            cost: cost.unwrap_or(0),
        };
        count_late(&txn, came.slot.project_id, late, received_at).await?;
        txn.commit().await?;
        return Ok(());
    }
    let failure = match answer {
        Ok(answer) => {
            let arrived = Arrived {
                origin: Origin::of_slot(came.slot),
                plugin: came.plugin,
                asked_at: came.asked_at,
                received_at,
                stored_at: received_at,
                answer: &answer,
                kept: &kept(&answer).led_to(&led),
            };
            let state = state_of(arrived.kept.outcome);
            let answer_id = keep(&txn, cx.ids(), arrived).await?;
            read_soon(cx, &txn, came.slot.project_id).await?;
            let end = SlotEnd::Asked {
                state,
                answer: answer_id,
            };
            slots::end(&txn, id, end, came.price, received_at).await?;
            came_back(&txn, came.engine).await?;
            None
        }
        Err(error) => {
            failed_attempt(&txn, came.engine, received_at, received_at + REST).await?;
            let attempt = came.slot.attempt + 1;
            if let Some(at) = again_at(came, &error, received_at) {
                slots::back_off(&txn, id, received_at).await?;
                txn.commit().await?;
                let why = format!("attempt {attempt} failed, asked again later: {error}");
                return Err(JobError::not_now(why, (at - received_at).unsigned_abs()));
            }
            let price = failed_price(&error, came.price);
            slots::end(&txn, id, SlotEnd::Failed, price, received_at).await?;
            Some(error)
        }
    };
    count_again(cx, &txn, came.slot.project_id, [day_of(came.slot.due_at)]).await?;
    txn.commit().await?;
    // The slot says it failed; the job keeps what the engine said, for the log.
    failure.map_or(Ok(()), |error| Err(JobError::Permanent(error.to_string())))
}

/// What a failed attempt may have cost: nothing where nobody worked on the question, because the engine turned it away
/// for now or the account does not work, else its whole price, because nobody can say that it was not charged.
fn failed_price(error: &CallError, price: Option<u64>) -> Option<u64> {
    match error.kind {
        Failure::Retry | Failure::Halt => Some(0),
        Failure::Permanent => price,
    }
}

/// When a failed attempt is made again: only where the engine said the question did not go out and may be sent again,
/// after the wait of the attempt or the longer one the engine asked for, and while that stays within the cycle.
fn again_at(came: &Came<'_>, error: &CallError, now: OffsetDateTime) -> Option<OffsetDateTime> {
    if !came.again || error.kind != Failure::Retry {
        return None;
    }
    let per_day = u32::try_from(came.engine.samples_per_day).unwrap_or(1);
    let attempt = came.slot.attempt + 1;
    let ours = retry_at(attempt, came.slot.due_at, per_day, now)?;
    let asked = error.wait_seconds.and_then(|wait| i64::try_from(wait).ok());
    let theirs = now + time::Duration::seconds(asked.unwrap_or(0));
    let at = ours.max(theirs);
    (at <= came.slot.due_at + cycle(per_day)).then_some(at)
}

/// The collecting of the answer of one slow question.
pub(crate) struct Collect;

#[async_trait]
impl JobHandler<ModuleContext> for Collect {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let Some(slot) = slots::collecting(&txn, id).await? else {
            return Ok(());
        };
        if paused_since(&txn, slot.project_id).await?.is_some() {
            // The sweep queues the collecting again once the project resumes.
            return Ok(());
        }
        let engine = engine::Entity::find_by_id(slot.engine_id)
            .one(txn.conn())
            .await?;
        txn.commit().await?;
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let call = cx.call(&workspace);
        let found = match &engine {
            Some(engine) => engine_of(cx, &scope, &call, engine).await?,
            None => None,
        };
        let (Some(engine), Some((asking, route)), Some(ticket)) =
            (engine, found, slot.ticket.clone())
        else {
            return finish(cx, &scope, id, SlotEnd::Failed, None).await;
        };
        let held = Ticket {
            engine: engine.engine_key.clone(),
            ticket,
        };
        let answer = match asking.engine.collect(&call, held).await? {
            Collected::Ready { answer } => checked_answer(&route, answer),
            Collected::NotReady { wait_seconds } if cx.now() - slot.updated_at < LONGEST_WAIT => {
                let wait = Duration::from_secs(u64::from(wait_seconds.max(1)));
                return Err(JobError::not_now("the slow answer is not ready", wait));
            }
            Collected::NotReady { .. } => Err(CallError::permanent(
                "not_collected",
                "the slow answer did not come within a day",
            )),
        };
        let came = Came {
            slot: &slot,
            engine: &engine,
            plugin: &asking.plugin,
            asked_at: slot.updated_at,
            price: slot
                .price_estimate
                .and_then(|price| u64::try_from(price).ok()),
            again: false,
        };
        keep_what_came(cx, &scope, &came, answer).await
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        // The question went out; whatever stopped the collecting, its answer is lost.
        finish(cx, &scope, id, SlotEnd::Failed, None).await
    }
}

/// The slot, if it still waits, with its engine and prompt. A slot of a prompt that is off is taken back.
async fn ready(
    cx: &ModuleContext,
    scope: &TenantScope,
    id: Uuid,
) -> Result<Option<Ready>, JobError> {
    let txn = cx.txn(scope).await?;
    let Some(slot) = slots::waiting(&txn, id).await? else {
        return Ok(None);
    };
    let engine = engine::Entity::find_by_id(slot.engine_id)
        .one(txn.conn())
        .await?;
    let prompt = prompt::Entity::find_by_id(slot.prompt_id)
        .one(txn.conn())
        .await?;
    let (Some(engine), Some(prompt)) = (engine, prompt.filter(|prompt| prompt.enabled)) else {
        slots::take_back(&txn, &[id]).await?;
        txn.commit().await?;
        return Ok(None);
    };
    txn.commit().await?;
    Ok(Some(Ready {
        slot,
        engine,
        prompt,
    }))
}

/// The budget of the workspace, and what one more sample at this price costs with the judge's reading: whether it stays
/// under the money of the month and the attempts of the day.
async fn budget_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    ready: &Ready,
    price: Option<u64>,
) -> Result<(Budget, u64), JobError> {
    let ceiling: Ceiling = cx.settings(scope).await?;
    let cap: PromptCap = cx.settings(scope).await?;
    let prices: Prices = cx.settings(scope).await?;
    let txn = cx.txn(scope).await?;
    let brand = brand_row(&txn, ready.slot.project_id).await?;
    let judge = if a_model_reads(brand.as_ref()) {
        prices.judge_micros()
    } else {
        0
    };
    let cost = price.unwrap_or(0).saturating_add(judge);
    let budget = budget(&txn, ceiling.micros(), cap.prompts, cx.now()).await?;
    txn.commit().await?;
    Ok((budget, cost))
}

/// Tells once a month for a project that the ceiling of the month stopped its checks, with the amounts; again only when
/// a raised ceiling stops them too.
async fn ceiling_reached(
    cx: &ModuleContext,
    scope: &TenantScope,
    project: Uuid,
    budget: &Budget,
) -> Result<(), JobError> {
    let Some(ceiling) = budget.ceiling_micros else {
        return Ok(());
    };
    let month = Month::of(cx.now()).written();
    let txn = cx.txn(scope).await?;
    if tell_ceiling(&txn, project, &month, ceiling).await? {
        let reached = CeilingReached {
            project,
            month,
            ceiling_micros: ceiling,
            spent_micros: budget.spent_micros,
        };
        cx.events().emit(&txn, &reached).await?;
    }
    txn.commit().await?;
    Ok(())
}

/// The plugin of the engine and its route, while the plugin is on, connected and still offers it.
async fn engine_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    engine: &engine::Model,
) -> Result<Option<(Asking, Route)>, JobError> {
    let found = answer_engines(cx, scope).await?;
    for asking in found
        .into_iter()
        .filter(|one| one.plugin == engine.plugin_id)
    {
        let routes = asking.engine.routes(call, Nothing {}).await?;
        if let Some(route) = routes.find(&engine.engine_key).cloned() {
            return Ok(Some((asking, route)));
        }
    }
    Ok(None)
}

/// The answer of a fast question, as long as it keeps the rules of its route.
fn answered(route: &Route, asked: Asked) -> Answer<EngineAnswer> {
    match asked {
        Asked::Answered { answer } => checked_answer(route, answer),
        Asked::Queued { .. } => Err(CallError::permanent(
            "queued",
            "a question asked at once came back queued",
        )),
    }
}

const fn state_of(outcome: Outcome) -> SlotState {
    match outcome {
        Outcome::Answered => SlotState::Answered,
        Outcome::Refused => SlotState::Refused,
        Outcome::Empty => SlotState::Empty,
    }
}

async fn finish(
    cx: &ModuleContext,
    scope: &TenantScope,
    id: Uuid,
    end: SlotEnd,
    price: Option<u64>,
) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    slots::end(&txn, id, end, price, cx.now()).await?;
    txn.commit().await?;
    Ok(())
}
