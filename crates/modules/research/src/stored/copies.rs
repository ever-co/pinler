// SPDX-License-Identifier: Apache-2.0
//! Every stored answer once, for a module that keeps its own copy: in the order the runs of a project got their places,
//! and in a run in the order it found them.

use std::collections::HashMap;

use ever_pinler_core::contract::Answer;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::Project;
use ever_pinler_research_data_api::{
    AnswerLink, AnswersPage, CapturedBy, RunId, StoredAnswer, unknown_cursor,
};
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, JoinType, QueryFilter as _, QueryOrder as _,
    QuerySelect as _, RelationDef,
};
use serde_json::Value;
use uuid::Uuid;

use super::questions::place;
use crate::figures::answers_of;
use crate::figures::written::text_of;
use crate::service::Done;
use crate::tables::{answer, run};

/// The place of an answer: that of its run, and its own among the findings of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cursor {
    run: i64,
    position: i32,
}

impl Cursor {
    /// Before the first answer.
    const START: Self = Self {
        run: 0,
        position: -1,
    };

    fn read(text: Option<&str>) -> Answer<Self> {
        let Some(text) = text else {
            return Ok(Self::START);
        };
        let read = || {
            let (run, position) = text.split_once('.')?;
            Some(Self {
                run: run.parse().ok()?,
                position: position.parse().ok()?,
            })
        };
        let cursor = read().filter(|cursor| cursor.written() == text);
        cursor.ok_or_else(unknown_cursor)
    }

    fn written(self) -> String {
        format!("{}.{}", self.run, self.position)
    }
}

fn run_of_answer() -> RelationDef {
    answer::Entity::belongs_to(run::Entity)
        .from((answer::Column::WorkspaceId, answer::Column::RunId))
        .to((run::Column::WorkspaceId, run::Column::Id))
        .into()
}

/// The answers of a project after a cursor. The rows only say which answers there are: what an answer says is read
/// from the findings of its run.
pub(super) async fn after(
    txn: &TenantTxn,
    project: &Project,
    cursor: Option<&str>,
    limit: usize,
) -> Done<AnswersPage> {
    let start = Cursor::read(cursor)?;
    let mut places = places(txn, project.id.0, start, limit + 1).await?;
    let more = places.len() > limit;
    places.truncate(limit);
    let last = places.last().map_or(start, |(cursor, _)| *cursor);
    let runs: Vec<Uuid> = places.iter().map(|(_, run)| *run).collect();
    let mut answers = answers(txn, &project.domain, runs).await?;
    let page = places.into_iter();
    let page = page.filter_map(|(cursor, run)| answers.remove(&(run, cursor.position)));
    Ok(AnswersPage {
        answers: page.collect(),
        cursor: last.written(),
        more,
    })
}

async fn places(
    txn: &TenantTxn,
    project: Uuid,
    start: Cursor,
    limit: usize,
) -> Result<Vec<(Cursor, Uuid)>, DbErr> {
    use answer::Column as A;
    use run::Column as R;
    let place = [
        Expr::col((run::Entity, R::AnswersOrder)),
        Expr::col((answer::Entity, A::Position)),
    ];
    let start = [Expr::value(start.run), Expr::value(start.position)];
    let rows: Vec<(i64, i32, Uuid)> = answer::Entity::find()
        .select_only()
        .join(JoinType::InnerJoin, run_of_answer())
        .column(R::AnswersOrder)
        .columns([A::Position, A::RunId])
        .filter(A::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(A::ProjectId.eq(project))
        .filter(Expr::tuple(place).gt(Expr::tuple(start)))
        .order_by_asc(R::AnswersOrder)
        .order_by_asc(A::Position)
        .limit(u64::try_from(limit).unwrap_or(u64::MAX))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(order, position, id)| {
            (
                Cursor {
                    run: order,
                    position,
                },
                id,
            )
        })
        .collect())
}

/// Every answer of some runs, by run and position.
async fn answers(
    txn: &TenantTxn,
    domain: &str,
    runs: Vec<Uuid>,
) -> Result<HashMap<(Uuid, i32), StoredAnswer>, DbErr> {
    let runs = run::Entity::find()
        .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(run::Column::Id.is_in(runs))
        .all(txn.conn())
        .await?;
    let mut answers = HashMap::new();
    for run in &runs {
        for answer in answers_of(run, domain) {
            answers.insert((run.id, answer.position), stored(run, answer));
        }
    }
    Ok(answers)
}

fn stored(run: &run::Model, answer: crate::figures::Answer) -> StoredAnswer {
    let findings = run.observations.as_array().map_or(&[][..], Vec::as_slice);
    let found = usize::try_from(answer.position).ok();
    let found = found.and_then(|position| findings.get(position));
    let text = found.and_then(|finding| finding.get("value")?.as_str());
    let searches = found.and_then(|finding| finding.get("details")?.get("searches"));
    let links = answer.links.iter();
    let links = links.filter_map(|position| link(findings.get(*position)?, *position));
    let captured_by = if answer.captured_at.is_some() {
        CapturedBy::Supplier
    } else {
        CapturedBy::Run
    };
    StoredAnswer {
        run: RunId(run.id),
        position: place(answer.position),
        provider: run.provider_id.clone(),
        series: run.series.clone(),
        returned: answer.returned,
        text: text.filter(|_| answer.returned).map(str::to_owned),
        prompt: answer.asked.prompt,
        engine: answer.asked.engine,
        method: answer.asked.method,
        model: answer.asked.model,
        market: answer.asked.market,
        language: answer.asked.language,
        links: links.collect(),
        searches: searches.and_then(texts),
        captured_at: answer.captured_at.unwrap_or(run.created_at),
        captured_by,
        stored_at: run.completed_at.unwrap_or(run.created_at),
    }
}

fn link(finding: &Value, position: usize) -> Option<AnswerLink> {
    let title = text_of(finding.get("label")).map(std::borrow::Cow::into_owned);
    Some(AnswerLink {
        url: finding.get("url")?.as_str()?.to_owned(),
        title: title.filter(|title| !title.trim().is_empty()),
        position: u32::try_from(position).ok()?,
    })
}

/// The texts of a list, or nothing when it holds anything else.
fn texts(list: &Value) -> Option<Vec<String>> {
    let texts = list.as_array()?.iter();
    texts.map(|one| one.as_str().map(str::to_owned)).collect()
}
