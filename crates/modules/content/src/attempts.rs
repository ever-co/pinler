// SPDX-License-Identifier: Apache-2.0
//! The attempts of Pinler to write articles, in the database.
//!
//! A headline has at most one attempt at work. An attempt only moves on from the state it was read in, so two servers
//! never both ask a model for it.

use std::collections::HashMap;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_model_api::ChatReply;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, Select};
use time::OffsetDateTime;

use crate::tables::kinds::AttemptState;
use crate::tables::{headline, writing_job};

fn all(txn: &TenantTxn) -> Select<writing_job::Entity> {
    let workspace = txn.scope().workspace().uuid();
    writing_job::Entity::find().filter(writing_job::Column::WorkspaceId.eq(workspace))
}

/// One attempt.
pub(crate) async fn by_id(txn: &TenantTxn, id: Uuid) -> Result<Option<writing_job::Model>, DbErr> {
    let found = all(txn).filter(writing_job::Column::Id.eq(id));
    found.one(txn.conn()).await
}

/// The attempt a request with this key started.
pub(crate) async fn of_request(
    txn: &TenantTxn,
    headline: Uuid,
    request: &str,
) -> Result<Option<writing_job::Model>, DbErr> {
    let found = all(txn)
        .filter(writing_job::Column::HeadlineId.eq(headline))
        .filter(writing_job::Column::RequestKey.eq(request));
    found.one(txn.conn()).await
}

/// The last attempt at a headline.
pub(crate) async fn latest(
    txn: &TenantTxn,
    headline: Uuid,
) -> Result<Option<writing_job::Model>, DbErr> {
    let mut found = latest_of(txn, &[headline]).await?;
    Ok(found.remove(&headline))
}

/// The last attempt at each of these headlines.
pub(crate) async fn latest_of(
    txn: &TenantTxn,
    headlines: &[Uuid],
) -> Result<HashMap<Uuid, writing_job::Model>, DbErr> {
    let rows = all(txn)
        .filter(writing_job::Column::HeadlineId.is_in(headlines.iter().copied()))
        .order_by_asc(writing_job::Column::RequestedAt)
        .order_by_asc(writing_job::Column::Id);
    // A later attempt takes the place of an earlier one.
    let rows = rows.all(txn.conn()).await?.into_iter();
    Ok(rows.map(|row| (row.headline_id, row)).collect())
}

/// A new attempt.
#[derive(Debug, Clone)]
pub(crate) struct NewAttempt {
    pub(crate) id: Uuid,
    pub(crate) request: Option<String>,
    pub(crate) writer: String,
}

/// Keeps an attempt that waits for its turn.
pub(crate) async fn queue(
    txn: &TenantTxn,
    headline: &headline::Model,
    new: NewAttempt,
    now: OffsetDateTime,
) -> Result<writing_job::Model, DbErr> {
    let row = writing_job::ActiveModel {
        id: Set(new.id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(headline.project_id),
        headline_id: Set(headline.id),
        request_key: Set(new.request),
        writer_id: Set(new.writer),
        state: Set(AttemptState::Queued),
        requested_at: Set(now),
        ..Default::default()
    };
    row.insert(txn.conn()).await
}

/// Takes a waiting attempt to work. False: another server has it, or it ended.
pub(crate) async fn begin(txn: &TenantTxn, id: Uuid, now: OffsetDateTime) -> Result<bool, DbErr> {
    let values = writing_job::ActiveModel {
        state: Set(AttemptState::Running),
        started_at: Set(Some(now)),
        ..Default::default()
    };
    moved(txn, id, &[AttemptState::Queued], values).await
}

/// How an attempt ended.
#[derive(Debug, Clone, Copy)]
pub(crate) enum End<'a> {
    /// Its draft is there.
    Done(Uuid),
    /// What a person reads.
    Failed(&'a str),
}

/// Ends an attempt that has not ended, with what the model counted. False: it had ended.
pub(crate) async fn end(
    txn: &TenantTxn,
    id: Uuid,
    end: End<'_>,
    reply: Option<&ChatReply>,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let count = |tokens: Option<u64>| tokens.and_then(|tokens| i64::try_from(tokens).ok());
    let mut values = writing_job::ActiveModel {
        model: Set(reply.and_then(|reply| reply.model.clone())),
        input_tokens: Set(reply.and_then(|reply| count(reply.input_tokens))),
        output_tokens: Set(reply.and_then(|reply| count(reply.output_tokens))),
        finished_at: Set(Some(now)),
        ..Default::default()
    };
    match end {
        End::Done(article) => {
            values.state = Set(AttemptState::Done);
            values.article_id = Set(Some(article));
        }
        End::Failed(sentence) => {
            values.state = Set(AttemptState::Failed);
            values.error = Set(Some(sentence.to_owned()));
        }
    }
    let at_work = [AttemptState::Queued, AttemptState::Running];
    moved(txn, id, &at_work, values).await
}

async fn moved(
    txn: &TenantTxn,
    id: Uuid,
    from: &[AttemptState],
    values: writing_job::ActiveModel,
) -> Result<bool, DbErr> {
    let update = writing_job::Entity::update_many()
        .set(values)
        .filter(writing_job::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(writing_job::Column::Id.eq(id))
        .filter(writing_job::Column::State.is_in(from.iter().copied()));
    Ok(update.exec(txn.conn()).await?.rows_affected == 1)
}

/// The project of an attempt.
pub(crate) fn project_of(row: &writing_job::Model) -> ProjectId {
    ProjectId::from(row.project_id)
}
