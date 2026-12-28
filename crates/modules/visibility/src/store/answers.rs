// SPDX-License-Identifier: Apache-2.0
//! The answers kept and what came with them.

use std::collections::BTreeMap;

use ever_pinler_answer_engine_api::{AnswerFormat as Written, EngineAnswer, SearchesOffer};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::QuerySelect;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use crate::domain::sampled::{Kept, Outcome};
use crate::store::companies::brand_row;
use crate::store::reading::NEW_ANSWER;
use crate::tables::answers::{answer, answer_extra, answer_search, citation, slot};
use crate::tables::kinds::{AnswerFormat, AnswerSource, ExtraKind, SearchesState};
use crate::tables::work::rebuild;

/// What the supplier said each of these answers cost, in millionths of a US dollar, for the answers it said it of.
pub(crate) async fn reported_costs(
    txn: &TenantTxn,
    answers: &[Uuid],
) -> Result<BTreeMap<Uuid, u64>, DbErr> {
    if answers.is_empty() {
        return Ok(BTreeMap::new());
    }
    let rows: Vec<(Uuid, Option<i64>)> = answer::Entity::find()
        .select_only()
        .column(answer::Column::Id)
        .column(answer::Column::ReportedCost)
        .filter(answer::Column::Id.is_in(answers.iter().copied()))
        .filter(answer::Column::ReportedCost.is_not_null())
        .into_tuple()
        .all(txn.conn())
        .await?;
    let reported = rows.into_iter().filter_map(|(id, cost)| {
        let micros = u64::try_from(cost?).ok()?;
        Some((id, micros))
    });
    Ok(reported.collect())
}

/// The searches the engines made while answering a prompt, in any answer of it, each as it was written.
pub(crate) async fn searches_of(
    txn: &TenantTxn,
    project: Uuid,
    prompt: Uuid,
) -> Result<Vec<String>, DbErr> {
    let answers: Vec<Uuid> = answer::Entity::find()
        .select_only()
        .column(answer::Column::Id)
        .filter(answer::Column::ProjectId.eq(project))
        .filter(answer::Column::PromptId.eq(prompt))
        .into_tuple()
        .all(txn.conn())
        .await?;
    if answers.is_empty() {
        return Ok(Vec::new());
    }
    answer_search::Entity::find()
        .select_only()
        .column(answer_search::Column::Query)
        .filter(answer_search::Column::ProjectId.eq(project))
        .filter(answer_search::Column::AnswerId.is_in(answers))
        .into_tuple()
        .all(txn.conn())
        .await
}

/// Where an answer belongs and how it came in.
pub(crate) struct Origin {
    pub(crate) workspace: Uuid,
    pub(crate) project: Uuid,
    /// The slot of a sampled answer.
    pub(crate) slot: Option<Uuid>,
    pub(crate) prompt: Uuid,
    pub(crate) engine: Uuid,
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) source: AnswerSource,
    /// The slot of a sampled answer, the id at its source of an imported one.
    pub(crate) source_ref: String,
}

impl Origin {
    /// The answer to a slot.
    pub(crate) fn of_slot(slot: &slot::Model) -> Self {
        Self {
            workspace: slot.workspace_id,
            project: slot.project_id,
            slot: Some(slot.id),
            prompt: slot.prompt_id,
            engine: slot.engine_id,
            country: slot.country.clone(),
            language: slot.language.clone(),
            source: AnswerSource::Sampled,
            source_ref: slot.id.to_string(),
        }
    }
}

/// An answer an engine gave, to a slot or before, at a source an import reads.
pub(crate) struct Arrived<'a> {
    pub(crate) origin: Origin,
    pub(crate) plugin: &'a str,
    pub(crate) asked_at: OffsetDateTime,
    /// When it came: of an imported answer, when its source got it.
    pub(crate) received_at: OffsetDateTime,
    /// Now. The feed gives the answers in the order they were stored.
    pub(crate) stored_at: OffsetDateTime,
    pub(crate) answer: &'a EngineAnswer,
    pub(crate) kept: &'a Kept,
}

/// Keeps an answer, sampled or imported, with its searches, extras and links, and queues it for its reading. A refused
/// or empty answer is never read: it names nobody, whatever its words. The answer is its id.
pub(crate) async fn keep(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    arrived: Arrived<'_>,
) -> Result<Uuid, DbErr> {
    let conn = txn.conn();
    let (origin, now) = (&arrived.origin, arrived.stored_at);
    let id = ids.next();
    answer::ActiveModel {
        id: Set(id),
        workspace_id: Set(origin.workspace),
        project_id: Set(origin.project),
        slot_id: Set(origin.slot),
        prompt_id: Set(origin.prompt),
        engine_id: Set(origin.engine),
        plugin_id: Set(arrived.plugin.to_owned()),
        model_version: Set(arrived.answer.model_version.clone()),
        country: Set(origin.country.clone()),
        language: Set(origin.language.clone()),
        asked_at: Set(arrived.asked_at),
        received_at: Set(arrived.received_at),
        text: Set(arrived.answer.text.clone()),
        format: Set(format_of(arrived.answer.format)),
        refused: Set(match arrived.kept.outcome {
            Outcome::Refused => Some(true),
            Outcome::Answered | Outcome::Empty => arrived.answer.refused,
        }),
        searches_state: Set(searches_of_answer(arrived.answer.searches.state)),
        source: Set(origin.source),
        source_ref: Set(origin.source_ref.clone()),
        derived_version: Set(0),
        reported_cost: Set(arrived
            .answer
            .reported_cost_micros
            .and_then(|cost| i64::try_from(cost).ok())),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(conn)
    .await?;
    let row = Row {
        ids,
        workspace: origin.workspace,
        project: origin.project,
        answer: id,
        now,
    };
    for (position, search) in (0..).zip(&arrived.kept.searches) {
        answer_search::ActiveModel {
            id: Set(ids.next()),
            workspace_id: Set(origin.workspace),
            project_id: Set(origin.project),
            answer_id: Set(id),
            position: Set(position),
            query: Set(search.query.clone()),
            query_key: Set(search.key.clone()),
            created_at: Set(now),
            updated_at: Set(now),
        }
        .insert(conn)
        .await?;
    }
    keep_extras(txn, &row, arrived.kept).await?;
    keep_links(txn, &row, arrived.kept).await?;
    if arrived.kept.outcome != Outcome::Answered {
        return Ok(id);
    }
    let stamp = brand_row(txn, origin.project)
        .await?
        .map_or(0, |brand| brand.revision);
    rebuild::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(origin.workspace),
        project_id: Set(origin.project),
        answer_id: Set(id),
        reason: Set(NEW_ANSWER.to_owned()),
        priority: Set(0),
        stamp: Set(stamp),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(conn)
    .await?;
    Ok(id)
}

/// What every row of one answer shares.
struct Row<'a> {
    ids: &'a dyn IdGenerator,
    workspace: Uuid,
    project: Uuid,
    answer: Uuid,
    now: OffsetDateTime,
}

async fn keep_extras(txn: &TenantTxn, row: &Row<'_>, kept: &Kept) -> Result<(), DbErr> {
    let (mut sponsored, mut products) = (0, 0);
    for extra in &kept.extras {
        let (kind, counter) = if extra.product {
            (ExtraKind::Product, &mut products)
        } else {
            (ExtraKind::Sponsored, &mut sponsored)
        };
        answer_extra::ActiveModel {
            id: Set(row.ids.next()),
            workspace_id: Set(row.workspace),
            project_id: Set(row.project),
            answer_id: Set(row.answer),
            kind: Set(kind),
            position: Set(*counter),
            title: Set(extra.title.clone()),
            url: Set(extra.url.clone()),
            company_id: Set(None),
            price: Set(extra.price.clone()),
            created_at: Set(row.now),
            updated_at: Set(row.now),
        }
        .insert(txn.conn())
        .await?;
        *counter += 1;
    }
    Ok(())
}

/// Keeps one citation per page, in the order the engine gave them, with the link as it was returned.
async fn keep_links(txn: &TenantTxn, row: &Row<'_>, kept: &Kept) -> Result<(), DbErr> {
    for (position, link) in (0..).zip(&kept.links) {
        citation::ActiveModel {
            id: Set(row.ids.next()),
            workspace_id: Set(row.workspace),
            project_id: Set(row.project),
            answer_id: Set(row.answer),
            position: Set(position),
            url_as_returned: Set(link.as_returned.clone()),
            url: Set(link.url.clone()),
            page_key: Set(link.page_key.clone()),
            domain: Set(link.domain.clone()),
            title: Set(link.title.clone()),
            kind: Set(None),
            page_type: Set(None),
            created_at: Set(row.now),
            updated_at: Set(row.now),
        }
        .insert(txn.conn())
        .await?;
    }
    Ok(())
}

const fn format_of(format: Written) -> AnswerFormat {
    match format {
        Written::Plain => AnswerFormat::Plain,
        Written::Markdown => AnswerFormat::Markdown,
        Written::Html => AnswerFormat::Html,
    }
}

const fn searches_of_answer(state: SearchesOffer) -> SearchesState {
    match state {
        SearchesOffer::Shown => SearchesState::Shown,
        SearchesOffer::Hidden => SearchesState::Hidden,
        SearchesOffer::NotOffered => SearchesState::NotOffered,
    }
}
