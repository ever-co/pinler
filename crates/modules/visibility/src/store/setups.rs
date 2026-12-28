// SPDX-License-Identifier: Apache-2.0
//! The runs of set-up research of a project.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::QueryOrder;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use crate::tables::kinds::SetupState;
use crate::tables::work::setup_run;

/// What a person starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewRun {
    pub(crate) project: Uuid,
    pub(crate) plugin: String,
    pub(crate) model: Option<String>,
    pub(crate) call: Uuid,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RunEnd {
    Done(Json),
    Refused(String),
    Failed(String),
}

pub(crate) async fn start(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
    run: NewRun,
) -> Result<setup_run::Model, DbErr> {
    let row = setup_run::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(run.project),
        state: Set(SetupState::Queued),
        plugin_id: Set(run.plugin),
        chosen_model: Set(run.model),
        message: Set(None),
        draft: Set(None),
        call_id: Set(Some(run.call)),
        created_at: Set(now),
        updated_at: Set(now),
    };
    row.insert(txn.conn()).await
}

/// Whether a run of a project is queued or at work.
pub(crate) async fn under_way(txn: &TenantTxn, project: Uuid) -> Result<bool, DbErr> {
    let open = [SetupState::Queued, SetupState::Running];
    let found = setup_run::Entity::find()
        .filter(setup_run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(setup_run::Column::ProjectId.eq(project))
        .filter(setup_run::Column::State.is_in(open))
        .one(txn.conn())
        .await?;
    Ok(found.is_some())
}

/// The newest run of a project.
pub(crate) async fn latest(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<setup_run::Model>, DbErr> {
    setup_run::Entity::find()
        .filter(setup_run::Column::ProjectId.eq(project))
        .order_by_desc(setup_run::Column::CreatedAt)
        .order_by_desc(setup_run::Column::Id)
        .one(txn.conn())
        .await
}

/// The newest run of a project that gave a draft.
pub(crate) async fn latest_done(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<setup_run::Model>, DbErr> {
    setup_run::Entity::find()
        .filter(setup_run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(setup_run::Column::ProjectId.eq(project))
        .filter(setup_run::Column::State.eq(SetupState::Done))
        .order_by_desc(setup_run::Column::CreatedAt)
        .order_by_desc(setup_run::Column::Id)
        .one(txn.conn())
        .await
}

/// Takes a queued run to ask its model. A run another worker took, or one that ended, is none.
pub(crate) async fn take(
    txn: &TenantTxn,
    run: Uuid,
    now: OffsetDateTime,
) -> Result<Option<setup_run::Model>, DbErr> {
    let taken = setup_run::Entity::update_many()
        .col_expr(setup_run::Column::State, Expr::value(SetupState::Running))
        .col_expr(setup_run::Column::UpdatedAt, Expr::value(now))
        .filter(setup_run::Column::Id.eq(run))
        .filter(setup_run::Column::State.eq(SetupState::Queued))
        .exec(txn.conn())
        .await?;
    if taken.rows_affected == 0 {
        return Ok(None);
    }
    setup_run::Entity::find_by_id(run).one(txn.conn()).await
}

/// Ends a run that has not ended yet.
pub(crate) async fn end(
    txn: &TenantTxn,
    run: Uuid,
    end: RunEnd,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let (state, message, draft) = match end {
        RunEnd::Done(draft) => (SetupState::Done, None, Some(draft)),
        RunEnd::Refused(words) => (SetupState::Refused, Some(words), None),
        RunEnd::Failed(sentence) => (SetupState::Failed, Some(sentence), None),
    };
    let message = message.map(|text| text.chars().take(1000).collect::<String>());
    let open = [SetupState::Queued, SetupState::Running];
    setup_run::Entity::update_many()
        .col_expr(setup_run::Column::State, Expr::value(state))
        .col_expr(setup_run::Column::Message, Expr::value(message))
        .col_expr(setup_run::Column::Draft, Expr::value(draft))
        .col_expr(setup_run::Column::UpdatedAt, Expr::value(now))
        .filter(setup_run::Column::Id.eq(run))
        .filter(setup_run::Column::State.is_in(open))
        .exec(txn.conn())
        .await?;
    Ok(())
}
