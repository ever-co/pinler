// SPDX-License-Identifier: Apache-2.0
//! Every query of this module. A person sees only their own conversations; every query names the workspace of its
//! transaction and the owner.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};
use time::OffsetDateTime;

use crate::tables::kinds::{MessageState, Place};
use crate::tables::{conversation, message, panel};

fn workspace_of(txn: &TenantTxn) -> Uuid {
    txn.scope().workspace().uuid()
}

fn own(txn: &TenantTxn, owner: &str) -> Select<conversation::Entity> {
    conversation::Entity::find()
        .filter(conversation::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(conversation::Column::Owner.eq(owner))
}

/// The conversations of the owner, the one touched last first.
pub(crate) async fn list(
    txn: &TenantTxn,
    owner: &str,
    (limit, offset): (u64, u64),
) -> Result<Vec<conversation::Model>, DbErr> {
    own(txn, owner)
        .order_by_desc(conversation::Column::UpdatedAt)
        .order_by_desc(conversation::Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await
}

pub(crate) async fn find(
    txn: &TenantTxn,
    owner: &str,
    id: Uuid,
) -> Result<Option<conversation::Model>, DbErr> {
    own(txn, owner)
        .filter(conversation::Column::Id.eq(id))
        .one(txn.conn())
        .await
}

/// Adds a conversation; its workspace is that of the transaction.
pub(crate) async fn add(
    txn: &TenantTxn,
    row: conversation::Model,
) -> Result<conversation::Model, DbErr> {
    let mut row = conversation::ActiveModel::from(row);
    row.workspace_id = Set(workspace_of(txn));
    row.insert(txn.conn()).await
}

/// Erases a conversation with its messages. False when the owner has none of that id.
pub(crate) async fn erase(txn: &TenantTxn, owner: &str, id: Uuid) -> Result<bool, DbErr> {
    let erased = conversation::Entity::delete_many()
        .filter(conversation::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(conversation::Column::Owner.eq(owner))
        .filter(conversation::Column::Id.eq(id))
        .exec(txn.conn())
        .await?;
    Ok(erased.rows_affected == 1)
}

/// Takes the right to write the next answer until `until`, unless another answer is being written. Asking to stop is
/// forgotten, and an answer a stopped server left half written is marked as stopped.
pub(crate) async fn take_writing(
    txn: &TenantTxn,
    id: Uuid,
    (now, until): (OffsetDateTime, OffsetDateTime),
) -> Result<bool, DbErr> {
    let free = Condition::any()
        .add(conversation::Column::WritingUntil.is_null())
        .add(conversation::Column::WritingUntil.lte(now));
    let taken = conversation::Entity::update_many()
        .col_expr(conversation::Column::WritingUntil, Expr::value(until))
        .col_expr(
            conversation::Column::StopAskedAt,
            Expr::value(Option::<OffsetDateTime>::None),
        )
        .col_expr(conversation::Column::UpdatedAt, Expr::value(now))
        .filter(conversation::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(conversation::Column::Id.eq(id))
        .filter(free)
        .exec(txn.conn())
        .await?;
    if taken.rows_affected != 1 {
        return Ok(false);
    }
    message::Entity::update_many()
        .col_expr(message::Column::State, Expr::value(MessageState::Stopped))
        .filter(message::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(message::Column::ConversationId.eq(id))
        .filter(message::Column::State.eq(MessageState::Writing))
        .exec(txn.conn())
        .await?;
    Ok(true)
}

/// Keeps the right to write a while longer.
pub(crate) async fn keep_writing(
    txn: &TenantTxn,
    id: Uuid,
    until: OffsetDateTime,
) -> Result<(), DbErr> {
    conversation::Entity::update_many()
        .col_expr(conversation::Column::WritingUntil, Expr::value(until))
        .filter(conversation::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(conversation::Column::Id.eq(id))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Gives the right to write back.
pub(crate) async fn end_writing(
    txn: &TenantTxn,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    conversation::Entity::update_many()
        .col_expr(
            conversation::Column::WritingUntil,
            Expr::value(Option::<OffsetDateTime>::None),
        )
        .col_expr(conversation::Column::UpdatedAt, Expr::value(now))
        .filter(conversation::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(conversation::Column::Id.eq(id))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Asks the answer being written to stop. False when none is.
pub(crate) async fn ask_to_stop(
    txn: &TenantTxn,
    owner: &str,
    (id, now): (Uuid, OffsetDateTime),
) -> Result<bool, DbErr> {
    let asked = conversation::Entity::update_many()
        .col_expr(conversation::Column::StopAskedAt, Expr::value(now))
        .filter(conversation::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(conversation::Column::Owner.eq(owner))
        .filter(conversation::Column::Id.eq(id))
        .filter(conversation::Column::WritingUntil.gt(now))
        .exec(txn.conn())
        .await?;
    Ok(asked.rows_affected == 1)
}

/// Whether somebody asked the answer being written to stop.
pub(crate) async fn stop_asked(txn: &TenantTxn, id: Uuid) -> Result<bool, DbErr> {
    let row = conversation::Entity::find_by_id(id)
        .filter(conversation::Column::WorkspaceId.eq(workspace_of(txn)))
        .one(txn.conn())
        .await?;
    Ok(row.is_some_and(|row| row.stop_asked_at.is_some()))
}

/// The messages of a conversation, the oldest first.
pub(crate) async fn messages(txn: &TenantTxn, id: Uuid) -> Result<Vec<message::Model>, DbErr> {
    message::Entity::find()
        .filter(message::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(message::Column::ConversationId.eq(id))
        .order_by_asc(message::Column::Position)
        .all(txn.conn())
        .await
}

/// Adds a message; its workspace is that of the transaction.
pub(crate) async fn add_message(
    txn: &TenantTxn,
    row: message::Model,
) -> Result<message::Model, DbErr> {
    let mut row = message::ActiveModel::from(row);
    row.workspace_id = Set(workspace_of(txn));
    row.insert(txn.conn()).await
}

/// Writes what changed on a message of the workspace.
pub(crate) async fn save_message(txn: &TenantTxn, row: message::Model) -> Result<(), DbErr> {
    let workspace = workspace_of(txn);
    let id = row.id;
    let mut changed = message::ActiveModel::from(row).reset_all();
    changed.workspace_id = Set(workspace);
    message::Entity::update_many()
        .set(changed)
        .filter(message::Column::WorkspaceId.eq(workspace))
        .filter(message::Column::Id.eq(id))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Erases one message of the workspace.
pub(crate) async fn erase_message(txn: &TenantTxn, id: Uuid) -> Result<(), DbErr> {
    message::Entity::delete_many()
        .filter(message::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(message::Column::Id.eq(id))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Names a conversation after its first question, when nobody named it.
pub(crate) async fn rename(txn: &TenantTxn, id: Uuid, title: &str) -> Result<(), DbErr> {
    conversation::Entity::update_many()
        .col_expr(conversation::Column::Title, Expr::value(title))
        .filter(conversation::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(conversation::Column::Id.eq(id))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Where the owner keeps the chat: their newest choice, when they made one.
pub(crate) async fn panel(txn: &TenantTxn, owner: &str) -> Result<Option<panel::Model>, DbErr> {
    panel::Entity::find()
        .filter(panel::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(panel::Column::Owner.eq(owner))
        .order_by_desc(panel::Column::UpdatedAt)
        .order_by_desc(panel::Column::Id)
        .one(txn.conn())
        .await
}

/// Keeps where the owner puts the chat; a value left out stays as it was.
pub(crate) async fn keep_panel(
    txn: &TenantTxn,
    (owner, id, now): (&str, Uuid, OffsetDateTime),
    (place, width): (Option<Place>, Option<i32>),
) -> Result<panel::Model, DbErr> {
    let Some(row) = panel(txn, owner).await? else {
        let row = panel::ActiveModel {
            id: Set(id),
            workspace_id: Set(workspace_of(txn)),
            owner: Set(owner.to_owned()),
            place: Set(place),
            width: Set(width),
            updated_at: Set(now),
        };
        return row.insert(txn.conn()).await;
    };
    let mut row = panel::ActiveModel::from(row);
    if place.is_some() {
        row.place = Set(place);
    }
    if width.is_some() {
        row.width = Set(width);
    }
    row.updated_at = Set(now);
    panel::Entity::update(row)
        .validate()?
        .filter(panel::Column::WorkspaceId.eq(workspace_of(txn)))
        .exec(txn.conn())
        .await
}
