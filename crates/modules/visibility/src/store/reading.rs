// SPDX-License-Identifier: Apache-2.0
//! The answers waiting to be read, the companies they are read for, and what reading them keeps: a verdict per company
//! and answer, the calls of the judge, and the answers to read again later.

use std::collections::{BTreeSet, HashMap};

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_judge_model::Asked;
use sea_orm::ActiveValue::Set;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, OnConflict, Query};
use sea_orm::{QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::domain::reading::{Company, Row};
use crate::store::calls::{CallEnd, finish, reserve};
use crate::store::companies::{companies_of, names_changed};
use crate::tables::answers::answer;
use crate::tables::judged::verdict;
use crate::tables::kinds::{CallKind, CallOutcome, CompanyKind};
use crate::tables::work::rebuild;

/// The version of the reading an answer was last read by.
pub(crate) const READING: i32 = 1;

/// The reason of an answer read again because the judge left a company of it unjudged.
pub(crate) const UNJUDGED: &str = "unjudged";

/// The reason of an answer that no reading has seen yet. It stays whatever changes before that.
pub(crate) const NEW_ANSWER: &str = "new_answer";

/// The reason of an answer read again because names of a company changed.
pub(crate) const NAMES_CHANGED: &str = "names_changed";

/// The reason of an answer read again because only a domain went to a company or away from one. No model is asked.
pub(crate) const DOMAINS_MOVED: &str = "domains_moved";

/// The reason of an answer read again because another judge reads the answers now: a model instead of the names, or the
/// other way round.
pub(crate) const JUDGE_CHANGED: &str = "judge_changed";

/// The lowest priority, for older answers.
const OLDER: i32 = 2;

/// The verdict rows written in one statement.
const ROWS_AT_ONCE: usize = 500;

/// An answer waiting to be read, with its place in the queue.
#[derive(Debug, Clone)]
pub(crate) struct Waiting {
    pub(crate) queued: rebuild::Model,
    pub(crate) answer: answer::Model,
}

/// One answer read: its verdicts, and whether the judge left a company of it for later.
#[derive(Debug)]
pub(crate) struct Read<'a> {
    pub(crate) waiting: &'a Waiting,
    pub(crate) rows: Vec<Row>,
    pub(crate) again: bool,
}

/// The brand and its competitors that were not merged, as the answers are read for them.
pub(crate) async fn tracked(txn: &TenantTxn, project: Uuid) -> Result<Vec<Company>, DbErr> {
    let mut read = companies_of(txn, project, CompanyKind::Brand).await?;
    read.extend(companies_of(txn, project, CompanyKind::Competitor).await?);
    let companies = read.into_iter().map(|one| Company {
        id: one.company.id,
        changed_at: names_changed(&one.company),
        names: one.names,
        domains: one.domains.into_iter().map(|(domain, _)| domain).collect(),
        description: one.company.description.unwrap_or_default(),
    });
    Ok(companies.collect())
}

/// The next answers to read: those of the most urgent priority that is due, the newest first. Those that wait only
/// because a domain moved come apart from the others, up to `most.1` of them; of the others come up to `most.0`.
pub(crate) async fn next_answers(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
    most: (u64, u64),
) -> Result<Vec<Waiting>, DbErr> {
    let conn = txn.conn();
    let first = rebuild::Entity::find()
        .filter(rebuild::Column::ProjectId.eq(project))
        .filter(rebuild::Column::CreatedAt.lte(now))
        .order_by_asc(rebuild::Column::Priority)
        .one(conn)
        .await?;
    let Some(first) = first else {
        return Ok(Vec::new());
    };
    let (alike, most) = if first.reason == DOMAINS_MOVED {
        (rebuild::Column::Reason.eq(DOMAINS_MOVED), most.1)
    } else {
        (rebuild::Column::Reason.ne(DOMAINS_MOVED), most.0)
    };
    let queued = Query::select()
        .column(rebuild::Column::AnswerId)
        .from(rebuild::Entity)
        .and_where(rebuild::Column::ProjectId.eq(project))
        .and_where(rebuild::Column::Priority.eq(first.priority))
        .and_where(alike)
        .and_where(rebuild::Column::CreatedAt.lte(now))
        .to_owned();
    let answers = answer::Entity::find()
        .filter(answer::Column::Id.in_subquery(queued))
        .order_by_desc(answer::Column::ReceivedAt)
        .order_by_asc(answer::Column::Id)
        .limit(most)
        .all(conn)
        .await?;
    let ids: Vec<Uuid> = answers.iter().map(|one| one.id).collect();
    let rows = rebuild::Entity::find()
        .filter(rebuild::Column::AnswerId.is_in(ids))
        .all(conn)
        .await?;
    let mut by_answer: HashMap<Uuid, rebuild::Model> =
        rows.into_iter().map(|one| (one.answer_id, one)).collect();
    let waiting = answers.into_iter().filter_map(|answer| {
        let queued = by_answer.remove(&answer.id)?;
        Some(Waiting { queued, answer })
    });
    Ok(waiting.collect())
}

/// The verdicts the answers have, by answer.
pub(crate) async fn verdicts_of(
    txn: &TenantTxn,
    answers: &[Uuid],
) -> Result<HashMap<Uuid, Vec<verdict::Model>>, DbErr> {
    let found = verdict::Entity::find()
        .filter(verdict::Column::AnswerId.is_in(answers.iter().copied()))
        .all(txn.conn())
        .await?;
    let mut by_answer: HashMap<Uuid, Vec<verdict::Model>> = HashMap::new();
    for one in found {
        by_answer.entry(one.answer_id).or_default().push(one);
    }
    Ok(by_answer)
}

/// A place as the table keeps it.
fn kept(at: usize) -> i32 {
    i32::try_from(at).unwrap_or(i32::MAX)
}

fn verdict_row(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
    read: &Read<'_>,
    row: &Row,
) -> verdict::ActiveModel {
    let answer = &read.waiting.answer;
    verdict::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(answer.project_id),
        answer_id: Set(answer.id),
        company_id: Set(row.company),
        state: Set(row.state),
        recommended: Set(row.recommended),
        tone: Set(row.tone),
        mention_confidence: Set(row.mention_confidence),
        tone_confidence: Set(row.tone_confidence),
        passage_start: Set(row.passage.map(|span| kept(span.start))),
        passage_end: Set(row.passage.map(|span| kept(span.end))),
        first_offset: Set(row.first_offset.map(kept)),
        mention_count: Set(kept(row.mention_count)),
        position: Set(row.position.map(kept)),
        judge_version: Set(row.judge_version.clone()),
        subject_key: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    }
}

/// Keeps the verdicts of the answers read, each in place of the one before, and takes them off the queue. An answer
/// queued again while it was read stays queued; one the judge left a company of waits `later` to be read again.
pub(crate) async fn keep_reads(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
    later: OffsetDateTime,
    reads: &[Read<'_>],
) -> Result<(), DbErr> {
    let conn = txn.conn();
    let rows: Vec<verdict::ActiveModel> = reads
        .iter()
        .flat_map(|read| read.rows.iter().map(move |row| (read, row)))
        .map(|(read, row)| verdict_row(txn, ids, now, read, row))
        .collect();
    let replace = OnConflict::columns([verdict::Column::AnswerId, verdict::Column::CompanyId])
        .update_columns([
            verdict::Column::State,
            verdict::Column::Recommended,
            verdict::Column::Tone,
            verdict::Column::MentionConfidence,
            verdict::Column::ToneConfidence,
            verdict::Column::PassageStart,
            verdict::Column::PassageEnd,
            verdict::Column::FirstOffset,
            verdict::Column::MentionCount,
            verdict::Column::Position,
            verdict::Column::JudgeVersion,
            verdict::Column::UpdatedAt,
        ])
        .to_owned();
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let chunk: Vec<verdict::ActiveModel> = rows.by_ref().take(ROWS_AT_ONCE).collect();
        verdict::Entity::insert_many(chunk)
            .on_conflict(replace.clone())
            .exec_without_returning(conn)
            .await?;
    }
    let read_now = |again: bool| {
        let unchanged = reads.iter().filter(move |read| read.again == again);
        unchanged.fold(Condition::any(), |any, read| {
            let queued = &read.waiting.queued;
            any.add(
                Condition::all()
                    .add(rebuild::Column::Id.eq(queued.id))
                    .add(rebuild::Column::UpdatedAt.eq(queued.updated_at)),
            )
        })
    };
    if reads.iter().any(|read| !read.again) {
        rebuild::Entity::delete_many()
            .filter(read_now(false))
            .exec(conn)
            .await?;
    }
    if reads.iter().any(|read| read.again) {
        rebuild::Entity::update_many()
            .col_expr(rebuild::Column::Reason, Expr::value(UNJUDGED))
            .col_expr(rebuild::Column::Priority, Expr::value(OLDER))
            .col_expr(rebuild::Column::CreatedAt, Expr::value(later))
            .col_expr(rebuild::Column::UpdatedAt, Expr::value(now))
            .filter(read_now(true))
            .exec(conn)
            .await?;
    }
    let answers: Vec<Uuid> = reads.iter().map(|read| read.waiting.answer.id).collect();
    answer::Entity::update_many()
        .col_expr(answer::Column::DerivedVersion, Expr::value(READING))
        .col_expr(answer::Column::UpdatedAt, Expr::value(now))
        .filter(answer::Column::Id.is_in(answers))
        .exec(conn)
        .await?;
    Ok(())
}

/// Those of these answers that are still there.
pub(crate) async fn answers_there(
    txn: &TenantTxn,
    answers: &[Uuid],
) -> Result<BTreeSet<Uuid>, DbErr> {
    let found: Vec<Uuid> = answer::Entity::find()
        .select_only()
        .column(answer::Column::Id)
        .filter(answer::Column::Id.is_in(answers.iter().copied()))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(found.into_iter().collect())
}

/// Writes each call of the judge to the ledger of the project, the price of reading an answer on its first call.
pub(crate) async fn count_calls(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
    project: Uuid,
    plugin: &str,
    asked: &[Asked],
    price_micros: i64,
) -> Result<(), DbErr> {
    for (place, one) in asked.iter().enumerate() {
        let call = reserve(txn, ids, now, project, CallKind::Judge, plugin).await?;
        let answered = one.answered_by.is_some() || one.output_tokens.is_some();
        let end = CallEnd {
            outcome: if answered {
                CallOutcome::Answered
            } else {
                CallOutcome::Refused
            },
            answered_by: one.answered_by.clone(),
            input_tokens: one.input_tokens,
            output_tokens: one.output_tokens,
            price_micros: (place == 0).then_some(price_micros),
        };
        finish(txn, call, end, now).await?;
    }
    Ok(())
}

/// When the next answer of the project is due to be read, if one waits.
pub(crate) async fn next_due(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<OffsetDateTime>, DbErr> {
    let first = rebuild::Entity::find()
        .select_only()
        .column(rebuild::Column::CreatedAt)
        .filter(rebuild::Column::ProjectId.eq(project))
        .order_by_asc(rebuild::Column::CreatedAt)
        .into_tuple::<OffsetDateTime>()
        .one(txn.conn())
        .await?;
    Ok(first)
}
