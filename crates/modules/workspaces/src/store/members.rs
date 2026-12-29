// SPDX-License-Identifier: Apache-2.0
//! Who joined which workspace.

use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::principal::Role;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_workspaces_api::Membership;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{Condition, QueryOrder as _, TryInsertResult};

use crate::tables::RoleWord;
use crate::tables::member::{ActiveModel, Column, Entity, Model};

fn this_one(asked: Membership) -> Condition {
    Condition::all()
        .add(Column::WorkspaceId.eq(asked.workspace.uuid()))
        .add(Column::PersonId.eq(asked.person.uuid()))
}

pub(crate) async fn role(txn: &Txn, asked: Membership) -> Result<Option<Role>, DbErr> {
    let query = Entity::find().filter(this_one(asked));
    let found = query.one(txn.conn()).await?;
    Ok(found.map(|row| row.role.into()))
}

/// Whether somebody else who joined the workspace is an owner of it.
pub(crate) async fn has_other_owner(txn: &Txn, than: Membership) -> Result<bool, DbErr> {
    let owners = Entity::find()
        .filter(Column::WorkspaceId.eq(than.workspace.uuid()))
        .filter(Column::PersonId.ne(than.person.uuid()))
        .filter(Column::Role.eq(RoleWord::from(Role::Owner)));
    Ok(owners.count(txn.conn()).await? > 0)
}

/// What this person joined, the oldest first.
pub(crate) async fn joined_by(txn: &Txn, person: PersonId) -> Result<Vec<Model>, DbErr> {
    let query = Entity::find()
        .filter(Column::PersonId.eq(person.uuid()))
        .order_by_asc(Column::CreatedAt)
        .order_by_asc(Column::WorkspaceId);
    query.all(txn.conn()).await
}

/// Who joined this workspace, the oldest first.
pub(crate) async fn who_joined(txn: &Txn, workspace: WorkspaceId) -> Result<Vec<Model>, DbErr> {
    let query = Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .order_by_asc(Column::CreatedAt)
        .order_by_asc(Column::PersonId);
    query.all(txn.conn()).await
}

/// False: this person joined the workspace before, and nothing changed.
pub(crate) async fn add(txn: &Txn, member: Model) -> Result<bool, DbErr> {
    let row = ActiveModel {
        workspace_id: Set(member.workspace_id),
        person_id: Set(member.person_id),
        role: Set(member.role),
        invited_by: Set(member.invited_by),
        created_at: Set(member.created_at),
    };
    let added = Entity::insert(row)
        .on_conflict(OnConflict::new().do_nothing().to_owned())
        .try_insert()
        .exec_without_returning(txn.conn())
        .await?;
    Ok(matches!(added, TryInsertResult::Inserted(1)))
}

/// The member with the new role. None: this person never joined, or has left.
pub(crate) async fn change_role(
    txn: &Txn,
    asked: Membership,
    role: RoleWord,
) -> Result<Option<Model>, DbErr> {
    let changed = Entity::update_many()
        .col_expr(Column::Role, Expr::value(role))
        .filter(this_one(asked))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(changed.into_iter().next())
}

/// False: this person never joined, or has left.
pub(crate) async fn remove(txn: &Txn, asked: Membership) -> Result<bool, DbErr> {
    let removed = Entity::delete_many().filter(this_one(asked));
    Ok(removed.exec(txn.conn()).await?.rows_affected == 1)
}
