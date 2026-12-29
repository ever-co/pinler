// SPDX-License-Identifier: Apache-2.0
//! Links that let somebody in.

use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_workspaces_api::Membership;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};
use time::OffsetDateTime;

use crate::tables::invitation::{ActiveModel, Column, Entity, Model};

/// How many the list shows.
const LISTED: u64 = 100;

/// Nobody used it, nobody took it back, and it has not ended.
fn is_open(now: OffsetDateTime) -> Condition {
    Condition::all()
        .add(Column::AcceptedAt.is_null())
        .add(Column::RevokedAt.is_null())
        .add(Column::EndsAt.gt(now))
}

fn this_one(workspace: WorkspaceId, id: Uuid) -> Condition {
    Condition::all()
        .add(Column::WorkspaceId.eq(workspace.uuid()))
        .add(Column::Id.eq(id))
}

pub(crate) async fn add(txn: &Txn, invitation: Model) -> Result<Model, DbErr> {
    let row = ActiveModel {
        id: Set(invitation.id),
        workspace_id: Set(invitation.workspace_id),
        role: Set(invitation.role),
        token_digest: Set(invitation.token_digest),
        created_by: Set(invitation.created_by),
        created_at: Set(invitation.created_at),
        ends_at: Set(invitation.ends_at),
        accepted_by: Set(None),
        accepted_at: Set(None),
        revoked_at: Set(None),
    };
    row.insert(txn.conn()).await
}

pub(crate) async fn count_open(
    txn: &Txn,
    workspace: WorkspaceId,
    now: OffsetDateTime,
) -> Result<u64, DbErr> {
    let query = Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .filter(is_open(now));
    query.count(txn.conn()).await
}

/// The newest first.
pub(crate) async fn list(txn: &Txn, workspace: WorkspaceId) -> Result<Vec<Model>, DbErr> {
    let query = Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .limit(LISTED);
    query.all(txn.conn()).await
}

pub(crate) async fn find(
    txn: &Txn,
    workspace: WorkspaceId,
    id: Uuid,
) -> Result<Option<Model>, DbErr> {
    let query = Entity::find().filter(this_one(workspace, id));
    query.one(txn.conn()).await
}

/// None: it is not open, or it is none of this workspace.
pub(crate) async fn revoke(
    txn: &Txn,
    workspace: WorkspaceId,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<Model>, DbErr> {
    let revoked = Entity::update_many()
        .col_expr(Column::RevokedAt, Expr::value(now))
        .filter(this_one(workspace, id))
        .filter(is_open(now))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(revoked.into_iter().next())
}

/// Takes back every open invitation this person made for the workspace.
pub(crate) async fn revoke_of(
    txn: &Txn,
    maker: Membership,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    Entity::update_many()
        .col_expr(Column::RevokedAt, Expr::value(now))
        .filter(Column::WorkspaceId.eq(maker.workspace.uuid()))
        .filter(Column::CreatedBy.eq(maker.person.uuid()))
        .filter(is_open(now))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The open invitation behind a link, whatever its workspace.
pub(crate) async fn behind(
    txn: &Txn,
    digest: [u8; 32],
    now: OffsetDateTime,
) -> Result<Option<Model>, DbErr> {
    let query = Entity::find()
        .filter(Column::TokenDigest.eq(digest.to_vec()))
        .filter(is_open(now));
    query.one(txn.conn()).await
}

/// The invitation behind a link that this person joined with.
pub(crate) async fn used_by(
    txn: &Txn,
    digest: [u8; 32],
    person: PersonId,
) -> Result<Option<Model>, DbErr> {
    let query = Entity::find()
        .filter(Column::TokenDigest.eq(digest.to_vec()))
        .filter(Column::AcceptedBy.eq(person.uuid()));
    query.one(txn.conn()).await
}

/// False: somebody used it first, or it was taken back or ended meanwhile.
pub(crate) async fn accept(
    txn: &Txn,
    workspace: WorkspaceId,
    id: Uuid,
    person: PersonId,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let accepted = Entity::update_many()
        .col_expr(Column::AcceptedAt, Expr::value(now))
        .col_expr(Column::AcceptedBy, Expr::value(person.uuid()))
        .filter(this_one(workspace, id))
        .filter(is_open(now))
        .exec(txn.conn())
        .await?;
    Ok(accepted.rows_affected == 1)
}
