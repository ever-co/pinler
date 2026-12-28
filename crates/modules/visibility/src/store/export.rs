// SPDX-License-Identifier: Apache-2.0
//! The answers of a project, page by page, each with all that came with it and what the judge ruled.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::tables::answers::{answer, answer_extra, answer_search, citation};
use crate::tables::judged::verdict;
use crate::tables::setup::{company, engine, prompt};

/// The place of an answer in the export: when it was asked, and its id.
pub(crate) type Place = (OffsetDateTime, Uuid);

/// An answer with all that belongs to it, each list in its order.
pub(crate) struct Whole {
    pub(crate) answer: answer::Model,
    pub(crate) prompt: String,
    pub(crate) engine: engine::Model,
    pub(crate) searches: Vec<answer_search::Model>,
    pub(crate) extras: Vec<answer_extra::Model>,
    pub(crate) citations: Vec<citation::Model>,
    pub(crate) verdicts: Vec<(company::Model, verdict::Model)>,
}

/// The next `most` answers of a project after a place, the earliest asked first.
pub(crate) async fn page_after(
    txn: &TenantTxn,
    project: Uuid,
    after: Option<Place>,
    most: u64,
) -> Result<Vec<Whole>, DbErr> {
    let conn = txn.conn();
    let mut found = answer::Entity::find().filter(answer::Column::ProjectId.eq(project));
    if let Some((asked_at, id)) = after {
        let same_time = Condition::all()
            .add(answer::Column::AskedAt.eq(asked_at))
            .add(answer::Column::Id.gt(id));
        let later = Condition::any()
            .add(answer::Column::AskedAt.gt(asked_at))
            .add(same_time);
        found = found.filter(later);
    }
    let answers = found
        .order_by_asc(answer::Column::AskedAt)
        .order_by_asc(answer::Column::Id)
        .limit(most)
        .all(conn)
        .await?;
    with_all(txn, project, answers).await
}

/// One answer of a project with all that belongs to it.
pub(crate) async fn whole(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<Whole>, DbErr> {
    let found = answer::Entity::find_by_id(id)
        .filter(answer::Column::ProjectId.eq(project))
        .all(txn.conn())
        .await?;
    Ok(with_all(txn, project, found).await?.pop())
}

/// These answers with all that belongs to each.
pub(super) async fn with_all(
    txn: &TenantTxn,
    project: Uuid,
    answers: Vec<answer::Model>,
) -> Result<Vec<Whole>, DbErr> {
    if answers.is_empty() {
        return Ok(Vec::new());
    }
    let conn = txn.conn();
    let ids: Vec<Uuid> = answers.iter().map(|one| one.id).collect();
    let prompts = prompt::Entity::find()
        .filter(prompt::Column::Id.is_in(answers.iter().map(|one| one.prompt_id)))
        .all(conn)
        .await?;
    let prompts: BTreeMap<Uuid, String> =
        prompts.into_iter().map(|one| (one.id, one.text)).collect();
    let engines = engine::Entity::find()
        .filter(engine::Column::ProjectId.eq(project))
        .all(conn)
        .await?;
    let companies = company::Entity::find()
        .filter(company::Column::ProjectId.eq(project))
        .all(conn)
        .await?;
    let searches = answer_search::Entity::find()
        .filter(answer_search::Column::AnswerId.is_in(ids.clone()))
        .order_by_asc(answer_search::Column::Position)
        .all(conn)
        .await?;
    let extras = answer_extra::Entity::find()
        .filter(answer_extra::Column::AnswerId.is_in(ids.clone()))
        .order_by_asc(answer_extra::Column::Position)
        .all(conn)
        .await?;
    let citations = citation::Entity::find()
        .filter(citation::Column::AnswerId.is_in(ids.clone()))
        .order_by_asc(citation::Column::Position)
        .all(conn)
        .await?;
    let verdicts = verdict::Entity::find()
        .filter(verdict::Column::AnswerId.is_in(ids))
        .order_by_asc(verdict::Column::Id)
        .all(conn)
        .await?;
    let mut searches = by_answer(searches, |one| one.answer_id);
    let mut extras = by_answer(extras, |one| one.answer_id);
    let mut citations = by_answer(citations, |one| one.answer_id);
    let mut verdicts = by_answer(verdicts, |one| one.answer_id);
    let mut whole = Vec::with_capacity(answers.len());
    for answer in answers {
        let Some(engine) = engines.iter().find(|one| one.id == answer.engine_id) else {
            continue;
        };
        let ruled = verdicts.remove(&answer.id).unwrap_or_default();
        let ruled = ruled.into_iter().filter_map(|verdict| {
            let company = companies.iter().find(|one| one.id == verdict.company_id)?;
            Some((company.clone(), verdict))
        });
        whole.push(Whole {
            prompt: prompts.get(&answer.prompt_id).cloned().unwrap_or_default(),
            engine: engine.clone(),
            searches: searches.remove(&answer.id).unwrap_or_default(),
            extras: extras.remove(&answer.id).unwrap_or_default(),
            citations: citations.remove(&answer.id).unwrap_or_default(),
            verdicts: ruled.collect(),
            answer,
        });
    }
    Ok(whole)
}

/// The rows of each answer, in the order they came.
fn by_answer<T>(rows: Vec<T>, answer_of: fn(&T) -> Uuid) -> BTreeMap<Uuid, Vec<T>> {
    let mut found: BTreeMap<Uuid, Vec<T>> = BTreeMap::new();
    for row in rows {
        found.entry(answer_of(&row)).or_default().push(row);
    }
    found
}
