// SPDX-License-Identifier: Apache-2.0
//! Keys people made for other programs. A key stands with its workspace; what a request carries and whose it is stands in
//! the table of digests, which is read before anybody knows a workspace.

use std::collections::BTreeSet;

use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_db::{DbErr, TenantTxn, Txn};
use ever_pinler_workspaces_api::KeyDigest;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Func;
use time::OffsetDateTime;

use crate::tables::{digest, key};

fn own(txn: &TenantTxn) -> Select<key::Entity> {
    let workspace = txn.scope().workspace().uuid();
    key::Entity::find().filter(key::Column::WorkspaceId.eq(workspace))
}

pub(crate) async fn add(
    txn: &TenantTxn,
    key: key::Model,
    digest: KeyDigest,
) -> Result<key::Model, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let row = key::ActiveModel {
        id: Set(key.id),
        workspace_id: Set(workspace),
        person_id: Set(key.person_id),
        name: Set(key.name),
        scope: Set(key.scope),
        created_at: Set(key.created_at),
        ends_at: Set(key.ends_at),
        revoked_at: Set(key.revoked_at),
        approval_by: Set(key.approval_by),
    };
    let added = row.insert(txn.conn()).await?;
    let line = digest::ActiveModel {
        digest: Set(digest.0.to_vec()),
        key_id: Set(added.id),
        workspace_id: Set(workspace),
        person_id: Set(added.person_id),
    };
    line.insert(txn.conn()).await?;
    Ok(added)
}

/// The workspace and the id of the key with this digest.
pub(crate) async fn behind(
    txn: &Txn,
    digest: KeyDigest,
) -> Result<Option<(WorkspaceId, KeyId)>, DbErr> {
    let query = digest::Entity::find().filter(digest::Column::Digest.eq(digest.0.to_vec()));
    let found = query.one(txn.conn()).await?;
    Ok(found.map(|line| (WorkspaceId(line.workspace_id), KeyId(line.key_id))))
}

/// The workspaces in which a person made keys.
pub(crate) async fn workspaces_of(
    txn: &Txn,
    person: PersonId,
) -> Result<BTreeSet<WorkspaceId>, DbErr> {
    let query = digest::Entity::find().filter(digest::Column::PersonId.eq(person.uuid()));
    let lines = query.all(txn.conn()).await?;
    let workspaces = lines.into_iter().map(|line| WorkspaceId(line.workspace_id));
    Ok(workspaces.collect())
}

/// The workspace in which this person made this key.
pub(crate) async fn workspace_of(
    txn: &Txn,
    person: PersonId,
    id: KeyId,
) -> Result<Option<WorkspaceId>, DbErr> {
    let query = digest::Entity::find()
        .filter(digest::Column::PersonId.eq(person.uuid()))
        .filter(digest::Column::KeyId.eq(id.uuid()));
    let found = query.one(txn.conn()).await?;
    Ok(found.map(|line| WorkspaceId(line.workspace_id)))
}

pub(crate) async fn find(txn: &TenantTxn, id: KeyId) -> Result<Option<key::Model>, DbErr> {
    let query = own(txn).filter(key::Column::Id.eq(id.uuid()));
    query.one(txn.conn()).await
}

/// The keys of a person in this workspace, in no order.
pub(crate) async fn made_by(txn: &TenantTxn, person: PersonId) -> Result<Vec<key::Model>, DbErr> {
    let query = own(txn).filter(key::Column::PersonId.eq(person.uuid()));
    query.all(txn.conn()).await
}

/// Gives this key the right to approve for a person, or takes it back. False: it stood like that already.
pub(crate) async fn set_approval(
    txn: &TenantTxn,
    id: KeyId,
    by: Option<PersonId>,
) -> Result<bool, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let stood_otherwise = match by {
        Some(_) => key::Column::ApprovalBy.is_null(),
        None => key::Column::ApprovalBy.is_not_null(),
    };
    let changed = key::Entity::update_many()
        .col_expr(key::Column::ApprovalBy, Expr::value(by.map(PersonId::uuid)))
        .filter(key::Column::WorkspaceId.eq(workspace))
        .filter(key::Column::Id.eq(id.uuid()))
        .filter(stood_otherwise)
        .exec(txn.conn())
        .await?;
    Ok(changed.rows_affected == 1)
}

/// A second time keeps the date of the first. False: it is no key of this person here.
pub(crate) async fn revoke(
    txn: &TenantTxn,
    person: PersonId,
    id: KeyId,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let before = Expr::col(key::Column::RevokedAt);
    let first_time = Func::coalesce([before, Expr::value(now)]);
    let revoked = key::Entity::update_many()
        .col_expr(key::Column::RevokedAt, first_time.into())
        .filter(key::Column::WorkspaceId.eq(workspace))
        .filter(key::Column::PersonId.eq(person.uuid()))
        .filter(key::Column::Id.eq(id.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(revoked.rows_affected == 1)
}
