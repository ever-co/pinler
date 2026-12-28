// SPDX-License-Identifier: Apache-2.0
//! The attempts of Pinler to write mini-tools, in the database. An article has at most one attempt at work.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_model_api::ChatReply;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, Select, SqlErr};
use time::OffsetDateTime;

use crate::checks::Checks;
use crate::drafts::stored;
use crate::tables::kinds::AttemptState;
use crate::tables::{article, tool_job};

fn all(txn: &TenantTxn) -> Select<tool_job::Entity> {
    let workspace = txn.scope().workspace().uuid();
    tool_job::Entity::find().filter(tool_job::Column::WorkspaceId.eq(workspace))
}

/// One attempt.
pub(crate) async fn by_id(txn: &TenantTxn, id: Uuid) -> Result<Option<tool_job::Model>, DbErr> {
    let found = all(txn).filter(tool_job::Column::Id.eq(id));
    found.one(txn.conn()).await
}

/// The attempt a request with this key started.
pub(crate) async fn of_request(
    txn: &TenantTxn,
    article: Uuid,
    request: &str,
) -> Result<Option<tool_job::Model>, DbErr> {
    let found = all(txn)
        .filter(tool_job::Column::ArticleId.eq(article))
        .filter(tool_job::Column::RequestKey.eq(request));
    found.one(txn.conn()).await
}

/// The last attempt at an article.
pub(crate) async fn latest(
    txn: &TenantTxn,
    article: Uuid,
) -> Result<Option<tool_job::Model>, DbErr> {
    let found = all(txn)
        .filter(tool_job::Column::ArticleId.eq(article))
        .order_by_desc(tool_job::Column::RequestedAt)
        .order_by_desc(tool_job::Column::Id);
    found.one(txn.conn()).await
}

/// A new attempt.
#[derive(Debug, Clone)]
pub(crate) struct NewToolAttempt {
    pub(crate) id: Uuid,
    pub(crate) request: Option<String>,
    pub(crate) writer: String,
    pub(crate) description: String,
    pub(crate) height: Option<i32>,
}

/// Keeps an attempt that waits for its turn. None: another request for this article was faster.
pub(crate) async fn queue(
    txn: &TenantTxn,
    article: &article::Model,
    new: NewToolAttempt,
    now: OffsetDateTime,
) -> Result<Option<tool_job::Model>, DbErr> {
    let row = tool_job::ActiveModel {
        id: Set(new.id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(article.project_id),
        article_id: Set(article.id),
        request_key: Set(new.request),
        writer_id: Set(new.writer),
        description: Set(new.description),
        height: Set(new.height),
        revision: Set(article.revision),
        state: Set(AttemptState::Queued),
        checks: Set(stored(&Checks::default())?),
        requested_at: Set(now),
        ..Default::default()
    };
    match row.insert(txn.conn()).await {
        Ok(row) => Ok(Some(row)),
        Err(error) if is_taken(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

fn is_taken(error: &DbErr) -> bool {
    matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_)))
}

/// Takes a waiting attempt to work. False: another server has it, or it ended.
pub(crate) async fn begin(txn: &TenantTxn, id: Uuid, now: OffsetDateTime) -> Result<bool, DbErr> {
    let values = tool_job::ActiveModel {
        state: Set(AttemptState::Running),
        started_at: Set(Some(now)),
        ..Default::default()
    };
    moved(txn, id, &[AttemptState::Queued], values).await
}

/// How an attempt ended.
#[derive(Debug, Clone)]
pub(crate) enum ToolEnd {
    /// This revision of the article holds the tool.
    Done(i32),
    /// What a person reads, with the checks that kept the tool off the article.
    Failed { sentence: String, checks: Checks },
}

impl ToolEnd {
    pub(crate) fn failed(sentence: impl Into<String>) -> Self {
        Self::Failed {
            sentence: sentence.into(),
            checks: Checks::default(),
        }
    }
}

/// Ends an attempt that has not ended, with what the model counted. False: it had ended.
pub(crate) async fn end(
    txn: &TenantTxn,
    id: Uuid,
    end: ToolEnd,
    reply: Option<&ChatReply>,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let count = |tokens: Option<u64>| tokens.and_then(|tokens| i64::try_from(tokens).ok());
    let mut values = tool_job::ActiveModel {
        model: Set(reply.and_then(|reply| reply.model.clone())),
        input_tokens: Set(reply.and_then(|reply| count(reply.input_tokens))),
        output_tokens: Set(reply.and_then(|reply| count(reply.output_tokens))),
        finished_at: Set(Some(now)),
        ..Default::default()
    };
    match end {
        ToolEnd::Done(revision) => {
            values.state = Set(AttemptState::Done);
            values.saved_revision = Set(Some(revision));
        }
        ToolEnd::Failed { sentence, checks } => {
            values.state = Set(AttemptState::Failed);
            values.error = Set(Some(sentence));
            values.checks = Set(stored(&checks)?);
        }
    }
    let at_work = [AttemptState::Queued, AttemptState::Running];
    moved(txn, id, &at_work, values).await
}

async fn moved(
    txn: &TenantTxn,
    id: Uuid,
    from: &[AttemptState],
    values: tool_job::ActiveModel,
) -> Result<bool, DbErr> {
    let update = tool_job::Entity::update_many()
        .set(values)
        .filter(tool_job::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(tool_job::Column::Id.eq(id))
        .filter(tool_job::Column::State.is_in(from.iter().copied()));
    Ok(update.exec(txn.conn()).await?.rows_affected == 1)
}
