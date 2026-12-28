// SPDX-License-Identifier: Apache-2.0
//! The slots of a project: the pairs that are asked, the slots ahead, and the state of each slot as it is asked.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{CaseStatement, Expr, ExprTrait, OnConflict};
use sea_orm::{Condition, QueryOrder, QuerySelect};
use time::{Duration, OffsetDateTime};

use crate::domain::schedule::{Ahead, Pair, Wanted};
use crate::tables::answers::slot;
use crate::tables::kinds::{Mode, SkipReason, SlotState};
use crate::tables::setup::{engine, prompt};

/// What a slot cost whose engine turned every question away, in millionths of a US dollar.
const NOTHING: i64 = 0;

/// Every prompt that is asked, up to `most`, on every engine that is on. A pair is new when it never had a slot.
pub(crate) async fn pairs(
    txn: &TenantTxn,
    project: Uuid,
    engines: &[engine::Model],
    most: u32,
    now: OffsetDateTime,
) -> Result<Vec<Pair>, DbErr> {
    let engines: Vec<&engine::Model> = engines.iter().filter(|one| one.enabled).collect();
    if engines.is_empty() {
        return Ok(Vec::new());
    }
    let prompts = prompt::Entity::find()
        .filter(prompt::Column::ProjectId.eq(project))
        .filter(prompt::Column::Enabled.eq(true))
        .order_by_asc(prompt::Column::CreatedAt)
        .order_by_asc(prompt::Column::Id)
        .limit(u64::from(most))
        .all(txn.conn())
        .await?;
    let asked: BTreeSet<(Uuid, Uuid)> = slot::Entity::find()
        .select_only()
        .column(slot::Column::PromptId)
        .column(slot::Column::EngineId)
        .distinct()
        .filter(slot::Column::ProjectId.eq(project))
        .into_tuple()
        .all(txn.conn())
        .await?
        .into_iter()
        .collect();
    let last: BTreeMap<(Uuid, Uuid), OffsetDateTime> = slot::Entity::find()
        .select_only()
        .column(slot::Column::PromptId)
        .column(slot::Column::EngineId)
        .column_as(slot::Column::DueAt.max(), "last")
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::DueAt.lt(now))
        .group_by(slot::Column::PromptId)
        .group_by(slot::Column::EngineId)
        .into_tuple::<(Uuid, Uuid, OffsetDateTime)>()
        .all(txn.conn())
        .await?
        .into_iter()
        .map(|(prompt, engine, last)| ((prompt, engine), last))
        .collect();
    let mut pairs = Vec::new();
    for prompt in &prompts {
        for engine in &engines {
            pairs.push(Pair {
                prompt: prompt.id,
                engine: engine.id,
                country: prompt.country.clone(),
                language: prompt.language.clone(),
                per_day: u32::try_from(engine.samples_per_day).unwrap_or(1),
                new: !asked.contains(&(prompt.id, engine.id)),
                last: last.get(&(prompt.id, engine.id)).copied(),
            });
        }
    }
    Ok(pairs)
}

/// The slots of a project at or after `now`.
pub(crate) async fn ahead(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<Ahead>, DbErr> {
    let rows = slot::Entity::find()
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::DueAt.gte(now))
        .all(txn.conn())
        .await?;
    let ahead = rows.into_iter().map(|row| Ahead {
        id: row.id,
        prompt: row.prompt_id,
        engine: row.engine_id,
        country: row.country,
        language: row.language,
        due: row.due_at,
        waiting: row.state == SlotState::Planned,
    });
    Ok(ahead.collect())
}

/// Adds the slots, waiting for their time. A scheduled slot of an engine whose route has a slow mode goes through it;
/// the first answer of a new pair goes fast. The answer holds each new id with its slot.
pub(crate) async fn add(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    wanted: Vec<Wanted>,
    slow: &BTreeSet<Uuid>,
    now: OffsetDateTime,
) -> Result<Vec<(Uuid, Wanted)>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let mut added = Vec::new();
    for one in wanted {
        let id = ids.next();
        let mode = if !one.first && slow.contains(&one.engine) {
            Mode::Slow
        } else {
            Mode::Fast
        };
        let row = slot::ActiveModel {
            id: Set(id),
            workspace_id: Set(workspace),
            project_id: Set(project),
            prompt_id: Set(one.prompt),
            engine_id: Set(one.engine),
            country: Set(one.country.clone()),
            language: Set(one.language.clone()),
            due_at: Set(one.due),
            state: Set(SlotState::Planned),
            reason: Set(None),
            attempt: Set(0),
            mode: Set(mode),
            answer_id: Set(None),
            price_estimate: Set(None),
            run_now: Set(false),
            ticket: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
        };
        row.insert(txn.conn()).await?;
        added.push((id, one));
    }
    Ok(added)
}

/// One engine a person asks a prompt of now, with what its plugin said it costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AskedNow {
    pub(crate) engine: Uuid,
    pub(crate) price: u64,
}

/// Adds one slot per engine for a prompt, due now and asked at once, from the prompt's own market. An engine whose run
/// now of this prompt still waits or is being asked gets none, even when another request adds it at this very moment:
/// the database keeps one such slot per prompt and engine. The answer holds the slots added.
pub(crate) async fn add_now(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    prompt: &prompt::Model,
    engines: &[AskedNow],
    now: OffsetDateTime,
) -> Result<Vec<slot::Model>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let mut added = Vec::new();
    for one in engines {
        let id = ids.next();
        let row = slot::ActiveModel {
            id: Set(id),
            workspace_id: Set(workspace),
            project_id: Set(prompt.project_id),
            prompt_id: Set(prompt.id),
            engine_id: Set(one.engine),
            country: Set(prompt.country.clone()),
            language: Set(prompt.language.clone()),
            due_at: Set(now),
            state: Set(SlotState::Planned),
            reason: Set(None),
            attempt: Set(0),
            mode: Set(Mode::Fast),
            answer_id: Set(None),
            price_estimate: Set(i64::try_from(one.price).ok()),
            run_now: Set(true),
            ticket: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
        };
        let once = OnConflict::new().do_nothing().to_owned();
        let inserted = slot::Entity::insert(row)
            .on_conflict(once)
            .exec_without_returning(txn.conn())
            .await?;
        if inserted == 1
            && let Some(kept) = slot::Entity::find_by_id(id).one(txn.conn()).await?
        {
            added.push(kept);
        }
    }
    Ok(added)
}

/// The engines that ask a prompt within minutes anyway: a slot of theirs waits and is due by `soon`, or is being asked.
/// A slot that waited or ran for longer than `stale` before now no longer counts.
pub(crate) async fn asked_soon(
    txn: &TenantTxn,
    prompt: Uuid,
    now: OffsetDateTime,
    soon: OffsetDateTime,
    stale: Duration,
) -> Result<BTreeSet<Uuid>, DbErr> {
    let waiting = Condition::all()
        .add(slot::Column::State.eq(SlotState::Planned))
        .add(slot::Column::DueAt.between(now - stale, soon));
    let running = Condition::all()
        .add(slot::Column::State.eq(SlotState::Running))
        .add(slot::Column::UpdatedAt.gte(now - stale));
    let engines: Vec<Uuid> = slot::Entity::find()
        .select_only()
        .column(slot::Column::EngineId)
        .distinct()
        .filter(slot::Column::PromptId.eq(prompt))
        .filter(Condition::any().add(waiting).add(running))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(engines.into_iter().collect())
}

/// The slots of a prompt, the latest due first, at most `most`.
pub(crate) async fn of_prompt(
    txn: &TenantTxn,
    project: Uuid,
    prompt: Uuid,
    most: u64,
) -> Result<Vec<slot::Model>, DbErr> {
    slot::Entity::find()
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::PromptId.eq(prompt))
        .order_by_desc(slot::Column::DueAt)
        .order_by_desc(slot::Column::Id)
        .limit(most)
        .all(txn.conn())
        .await
}

/// Takes back slots that wait for their time.
pub(crate) async fn take_back(txn: &TenantTxn, slots: &[Uuid]) -> Result<(), DbErr> {
    if slots.is_empty() {
        return Ok(());
    }
    slot::Entity::delete_many()
        .filter(slot::Column::Id.is_in(slots.iter().copied()))
        .filter(slot::Column::State.eq(SlotState::Planned))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Ends the waiting of every slot of a project that is paused, and gives their ids: one never asked goes, one that waits
/// for another attempt ends skipped.
pub(crate) async fn rest(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, DbErr> {
    let waiting: Vec<Uuid> = slot::Entity::find()
        .select_only()
        .column(slot::Column::Id)
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::State.eq(SlotState::Planned))
        .into_tuple()
        .all(txn.conn())
        .await?;
    slot::Entity::delete_many()
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::State.eq(SlotState::Planned))
        .filter(slot::Column::Attempt.eq(0))
        .exec(txn.conn())
        .await?;
    slot::Entity::update_many()
        .col_expr(slot::Column::State, Expr::value(SlotState::Skipped))
        .col_expr(slot::Column::Reason, Expr::value(SkipReason::Paused))
        .col_expr(slot::Column::UpdatedAt, Expr::value(now))
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::State.eq(SlotState::Planned))
        .exec(txn.conn())
        .await?;
    Ok(waiting)
}

/// Makes late the slots of an engine that were due before `before` and never started.
pub(crate) async fn make_late(
    txn: &TenantTxn,
    engine: Uuid,
    before: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<u64, DbErr> {
    let late = slot::Entity::update_many()
        .col_expr(slot::Column::State, Expr::value(SlotState::Late))
        .col_expr(slot::Column::UpdatedAt, Expr::value(now))
        .filter(slot::Column::EngineId.eq(engine))
        .filter(slot::Column::State.eq(SlotState::Planned))
        .filter(slot::Column::Attempt.eq(0))
        .filter(slot::Column::DueAt.lt(before))
        .exec(txn.conn())
        .await?;
    Ok(late.rows_affected)
}

/// Ends failed the slots of an engine waiting for another attempt that were due before `before`: the next slot of their
/// pair is due, and its answer stands for them. Every attempt of theirs was turned away, so they cost nothing.
pub(crate) async fn give_up(
    txn: &TenantTxn,
    engine: Uuid,
    before: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<u64, DbErr> {
    let ended = slot::Entity::update_many()
        .col_expr(slot::Column::State, Expr::value(SlotState::Failed))
        .col_expr(slot::Column::PriceEstimate, Expr::value(NOTHING))
        .col_expr(slot::Column::UpdatedAt, Expr::value(now))
        .filter(slot::Column::EngineId.eq(engine))
        .filter(slot::Column::State.eq(SlotState::Planned))
        .filter(slot::Column::Attempt.gt(0))
        .filter(slot::Column::DueAt.lt(before))
        .exec(txn.conn())
        .await?;
    Ok(ended.rows_affected)
}

/// The time of the first slot of an engine due before `before` that went without an answer since its last answer:
/// waiting, failed, late, or skipped because its route rests. None: the engine is on time. A slot still being asked,
/// and one skipped for a ceiling or a setting, says nothing of the engine.
pub(crate) async fn first_missed(
    txn: &TenantTxn,
    engine: Uuid,
    before: OffsetDateTime,
) -> Result<Option<OffsetDateTime>, DbErr> {
    let came_back = [SlotState::Answered, SlotState::Refused, SlotState::Empty];
    let last: Option<OffsetDateTime> = slot::Entity::find()
        .select_only()
        .column_as(slot::Column::DueAt.max(), "last")
        .filter(slot::Column::EngineId.eq(engine))
        .filter(slot::Column::State.is_in(came_back))
        .into_tuple()
        .one(txn.conn())
        .await?
        .flatten();
    let missed = Condition::any()
        .add(slot::Column::State.is_in([SlotState::Planned, SlotState::Failed, SlotState::Late]))
        .add(
            Condition::all()
                .add(slot::Column::State.eq(SlotState::Skipped))
                .add(slot::Column::Reason.eq(SkipReason::RoutePaused)),
        );
    let mut first = slot::Entity::find()
        .select_only()
        .column_as(slot::Column::DueAt.min(), "first")
        .filter(slot::Column::EngineId.eq(engine))
        .filter(slot::Column::DueAt.lt(before))
        .filter(missed);
    if let Some(last) = last {
        first = first.filter(slot::Column::DueAt.gt(last));
    }
    let found: Option<Option<OffsetDateTime>> = first.into_tuple().one(txn.conn()).await?;
    Ok(found.flatten())
}

/// The slots of a project that wait and are due by `until`.
pub(crate) async fn due_by(
    txn: &TenantTxn,
    project: Uuid,
    until: OffsetDateTime,
) -> Result<Vec<slot::Model>, DbErr> {
    slot::Entity::find()
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::State.eq(SlotState::Planned))
        .filter(slot::Column::DueAt.lte(until))
        .all(txn.conn())
        .await
}

/// The slots of a project that started before `before` and are still running.
pub(crate) async fn running_since(
    txn: &TenantTxn,
    project: Uuid,
    before: OffsetDateTime,
) -> Result<Vec<slot::Model>, DbErr> {
    slot::Entity::find()
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::State.eq(SlotState::Running))
        .filter(slot::Column::UpdatedAt.lt(before))
        .all(txn.conn())
        .await
}

/// A slot that waits for its time, or none.
pub(crate) async fn waiting(txn: &TenantTxn, id: Uuid) -> Result<Option<slot::Model>, DbErr> {
    slot::Entity::find_by_id(id)
        .filter(slot::Column::State.eq(SlotState::Planned))
        .one(txn.conn())
        .await
}

/// Starts a slot that waits, one attempt more, with what the question is expected to cost: from here on it counts as
/// spent, also where the worker stops before the answer. False: another worker started it, or it ended.
pub(crate) async fn start(
    txn: &TenantTxn,
    id: Uuid,
    price: Option<u64>,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let mut update = slot::Entity::update_many();
    if let Some(price) = price.and_then(|price| i64::try_from(price).ok()) {
        update = update.col_expr(slot::Column::PriceEstimate, Expr::value(price));
    }
    let started = update
        .col_expr(slot::Column::State, Expr::value(SlotState::Running))
        .col_expr(
            slot::Column::Attempt,
            Expr::col(slot::Column::Attempt).add(1),
        )
        .col_expr(slot::Column::UpdatedAt, Expr::value(now))
        .filter(slot::Column::Id.eq(id))
        .filter(slot::Column::State.eq(SlotState::Planned))
        .exec(txn.conn())
        .await?;
    Ok(started.rows_affected == 1)
}

/// Keeps the ticket of a slow question on its running slot.
pub(crate) async fn wait_for(txn: &TenantTxn, id: Uuid, ticket: &str) -> Result<(), DbErr> {
    slot::Entity::update_many()
        .col_expr(slot::Column::Ticket, Expr::value(ticket.to_owned()))
        .filter(slot::Column::Id.eq(id))
        .filter(slot::Column::State.eq(SlotState::Running))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// A running slot that waits for the answer of its slow question, or none.
pub(crate) async fn collecting(txn: &TenantTxn, id: Uuid) -> Result<Option<slot::Model>, DbErr> {
    slot::Entity::find_by_id(id)
        .filter(slot::Column::State.eq(SlotState::Running))
        .filter(slot::Column::Ticket.is_not_null())
        .one(txn.conn())
        .await
}

/// Whether a slot is still there: a deletion takes the slots a worker holds too.
pub(crate) async fn is_there(txn: &TenantTxn, id: Uuid) -> Result<bool, DbErr> {
    let found = slot::Entity::find_by_id(id).count(txn.conn()).await?;
    Ok(found > 0)
}

/// Puts a running slot back to wait for its next attempt. Only a question the engine turned away is asked again, and
/// that one cost nothing: while the slot waits, nothing of it counts as spent.
pub(crate) async fn back_off(txn: &TenantTxn, id: Uuid, now: OffsetDateTime) -> Result<(), DbErr> {
    slot::Entity::update_many()
        .col_expr(slot::Column::State, Expr::value(SlotState::Planned))
        .col_expr(slot::Column::UpdatedAt, Expr::value(now))
        .filter(slot::Column::Id.eq(id))
        .filter(slot::Column::State.eq(SlotState::Running))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// How a slot ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlotEnd {
    /// The engine answered; the state says how.
    Asked {
        state: SlotState,
        answer: Uuid,
    },
    Failed,
    Skipped(SkipReason),
}

/// Ends a slot that has not ended, with what the question was expected to cost where that is known. One that fails while
/// it waits has no question out, so it cost nothing.
pub(crate) async fn end(
    txn: &TenantTxn,
    id: Uuid,
    end: SlotEnd,
    price: Option<u64>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let (state, reason, answer) = match end {
        SlotEnd::Asked { state, answer } => (state, None, Some(answer)),
        SlotEnd::Failed => (SlotState::Failed, None, None),
        SlotEnd::Skipped(reason) => (SlotState::Skipped, Some(reason), None),
    };
    let mut update = slot::Entity::update_many()
        .col_expr(slot::Column::State, Expr::value(state))
        .col_expr(slot::Column::Reason, Expr::value(reason))
        .col_expr(slot::Column::AnswerId, Expr::value(answer))
        .col_expr(slot::Column::UpdatedAt, Expr::value(now));
    if let Some(price) = price.and_then(|price| i64::try_from(price).ok()) {
        update = update.col_expr(slot::Column::PriceEstimate, Expr::value(price));
    } else if end == SlotEnd::Failed {
        let waits = Expr::col(slot::Column::State).eq(SlotState::Planned);
        let kept = CaseStatement::new()
            .case(waits, NOTHING)
            .finally(Expr::col(slot::Column::PriceEstimate));
        update = update.col_expr(slot::Column::PriceEstimate, kept.into());
    }
    update
        .filter(slot::Column::Id.eq(id))
        .filter(slot::Column::State.is_in([SlotState::Planned, SlotState::Running]))
        .exec(txn.conn())
        .await?;
    Ok(())
}
