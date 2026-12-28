// SPDX-License-Identifier: Apache-2.0
//! Every query of this module on its runs.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::OnePerson;
use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::extension::postgres::PgExpr as _;
use sea_orm::sea_query::{Expr, ExprTrait as _, OnConflict};
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _, TryInsertResult};
use serde_json::json;
use time::OffsetDateTime;

use super::table::{ActiveModel, Column, Entity, Model};
use super::{ERASED, STOPPED_CODE, TOO_LONG, WORKING};

fn own(txn: &TenantTxn) -> Select<Entity> {
    let workspace = txn.scope().workspace().uuid();
    Entity::find().filter(Column::WorkspaceId.eq(workspace))
}

/// Adds a run; its workspace is that of the transaction.
pub(crate) async fn add(txn: &TenantTxn, run: Model) -> Result<Model, DbErr> {
    let mut row = ActiveModel::from(run);
    row.workspace_id = Set(txn.scope().workspace().uuid());
    row.insert(txn.conn()).await
}

pub(crate) async fn find(txn: &TenantTxn, id: Uuid) -> Result<Option<Model>, DbErr> {
    own(txn).filter(Column::Id.eq(id)).one(txn.conn()).await
}

/// Adds a run, unless the workspace has one with its request key. Then it answers nothing, once the other one is written.
pub(crate) async fn add_once(txn: &TenantTxn, run: Model) -> Result<Option<Model>, DbErr> {
    let id = run.id;
    let mut row = ActiveModel::from(run);
    row.workspace_id = Set(txn.scope().workspace().uuid());
    let there = OnConflict::columns([Column::WorkspaceId, Column::RequestKey])
        .do_nothing()
        .to_owned();
    let inserted = Entity::insert(row)
        .on_conflict(there)
        .try_insert()
        .exec_without_returning(txn.conn())
        .await?;
    if !matches!(inserted, TryInsertResult::Inserted(1)) {
        return Ok(None);
    }
    find(txn, id).await
}

/// The run another module asked for under this key.
pub(crate) async fn by_key(txn: &TenantTxn, key: Option<&str>) -> Result<Option<Model>, DbErr> {
    let Some(key) = key else {
        return Ok(None);
    };
    let query = own(txn).filter(Column::RequestKey.eq(key));
    query.one(txn.conn()).await
}

/// The runs of a project with one of these ids or keys, the oldest first.
pub(crate) async fn of_project(
    txn: &TenantTxn,
    project: Uuid,
    (ids, keys): (Vec<Uuid>, Vec<String>),
) -> Result<Vec<Model>, DbErr> {
    let is_named = Condition::any()
        .add(Column::Id.is_in(ids))
        .add(Column::RequestKey.is_in(keys));
    let query = own(txn)
        .filter(Column::ProjectId.eq(project))
        .filter(is_named)
        .order_by_asc(Column::StartedAt)
        .order_by_asc(Column::Id);
    query.all(txn.conn()).await
}

/// A run that a person started. One of a project is shown by the module that asked for it.
pub(crate) async fn of_the_page(txn: &TenantTxn, id: Uuid) -> Result<Option<Model>, DbErr> {
    let query = own(txn)
        .filter(Column::Id.eq(id))
        .filter(Column::ProjectId.is_null());
    query.one(txn.conn()).await
}

/// The runs that people started, the newest first.
pub(crate) async fn list(txn: &TenantTxn, limit: u64, offset: u64) -> Result<Vec<Model>, DbErr> {
    let query = own(txn)
        .filter(Column::ProjectId.is_null())
        .order_by_desc(Column::StartedAt)
        .order_by_desc(Column::Id)
        .limit(limit)
        .offset(offset);
    query.all(txn.conn()).await
}

/// Whether the time to be kept is over for a run of the workspace that still has its content.
pub(crate) async fn has_ended(txn: &TenantTxn, now: OffsetDateTime) -> Result<bool, DbErr> {
    let has_content = Condition::any()
        .add(Column::RequestKey.is_null())
        .add(Column::State.is_not_in([WORKING, ERASED]));
    let ended = own(txn)
        .filter(Column::KeepUntil.lte(now))
        .filter(has_content);
    Ok(ended.count(txn.conn()).await? > 0)
}

/// Erases the runs of the workspace whose time to be kept is over, and gives back how many there were. One with a key
/// loses its content alone: the key goes on naming it, so nobody pays for the same thing a second time.
pub(crate) async fn erase_ended(txn: &TenantTxn, now: OffsetDateTime) -> Result<u64, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let emptied = Entity::update_many()
        .set(emptied())
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::KeepUntil.lte(now))
        .filter(Column::RequestKey.is_not_null())
        .filter(Column::State.is_not_in([WORKING, ERASED]));
    let emptied = emptied.exec(txn.conn()).await?.rows_affected;
    let ended = Entity::delete_many()
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::KeepUntil.lte(now))
        .filter(Column::RequestKey.is_null());
    Ok(emptied + ended.exec(txn.conn()).await?.rows_affected)
}

/// A run without its content. Its id and key, its project, what it was for, its tool, its times and what it cost and
/// holds stay.
fn emptied() -> ActiveModel {
    ActiveModel {
        state: Set(ERASED.to_owned()),
        input: Set(json!({})),
        result: Set(None),
        rows: Set(None),
        total: Set(None),
        next: Set(None),
        raw: Set(None),
        work: Set(None),
        error_code: Set(None),
        error: Set(None),
        tried: Set(json!([])),
        next_tools: Set(json!([])),
        left_out: Set(json!([])),
        ..Default::default()
    }
}

/// Ends a run without its content. It keeps the name of this tool, the last one that was asked, also when the row names
/// the next one already.
pub(crate) async fn empty(
    txn: &TenantTxn,
    run: &Model,
    now: OffsetDateTime,
) -> Result<Option<Model>, DbErr> {
    let ended = ActiveModel {
        tool: Set(run.tool.clone()),
        service: Set(run.service.clone()),
        finished_at: Set(Some(now)),
        ..emptied()
    };
    let emptied = Entity::update_many()
        .set(ended)
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(run.id))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(emptied.into_iter().next())
}

/// The runs of the workspace that were made for a person and still have their content.
fn is_for(txn: &TenantTxn, person: &OnePerson) -> Condition {
    let ids = person.ids.iter().map(ToString::to_string);
    let whom = Expr::col(Column::WhatFor).cast_json_field("id");
    let project = person
        .project
        .map(|project| Column::ProjectId.eq(project.0));
    let older = person.before.map(|moment| Column::StartedAt.lt(moment));
    Condition::all()
        .add(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .add(whom.is_in(ids))
        .add(Column::State.ne(ERASED))
        .add_option(project)
        .add_option(older)
}

/// The runs that were made for a person, the oldest first.
pub(crate) async fn of_person(txn: &TenantTxn, person: &OnePerson) -> Result<Vec<Model>, DbErr> {
    let query = Entity::find()
        .filter(is_for(txn, person))
        .order_by_asc(Column::StartedAt)
        .order_by_asc(Column::Id);
    query.all(txn.conn()).await
}

/// Empties the runs that were made for a person, and marks those that go on, which end without their content. Gives back
/// how many runs changed.
pub(crate) async fn empty_of_person(txn: &TenantTxn, person: &OnePerson) -> Result<u64, DbErr> {
    let ended = Entity::update_many()
        .set(emptied())
        .filter(is_for(txn, person))
        .filter(Column::State.ne(WORKING));
    let ended = ended.exec(txn.conn()).await?.rows_affected;
    let mark = ActiveModel {
        person_gone: Set(true),
        ..Default::default()
    };
    let going_on = Entity::update_many()
        .set(mark)
        .filter(is_for(txn, person))
        .filter(Column::State.eq(WORKING))
        .filter(Column::PersonGone.eq(false));
    Ok(ended + going_on.exec(txn.conn()).await?.rows_affected)
}

/// Writes what changed on a run of the workspace that is still working and that nobody else has written since it was
/// read. One that ended keeps its end, because others were told of it, and one of another workspace stays as it is.
pub(crate) async fn save(txn: &TenantTxn, run: Model) -> Result<Option<Model>, DbErr> {
    let as_read = Condition::all()
        .add(Column::State.eq(WORKING))
        .add(Column::Writes.eq(run.writes));
    let writes = run.writes + 1;
    write_where(txn, Model { writes, ..run }, as_read).await
}

/// Writes the answer of a call on a run that was given up while the call was out, because the database was away from the
/// server that made it. What the service answered counts more than that nobody knew it.
pub(crate) async fn save_after_all(txn: &TenantTxn, run: Model) -> Result<Option<Model>, DbErr> {
    let given_up = Condition::all()
        .add(Column::State.eq("failed"))
        .add(Column::ErrorCode.is_in([STOPPED_CODE, TOO_LONG]))
        .add(Column::Writes.eq(run.writes + 1));
    let writes = run.writes + 2;
    write_where(txn, Model { writes, ..run }, given_up).await
}

async fn write_where(
    txn: &TenantTxn,
    run: Model,
    condition: Condition,
) -> Result<Option<Model>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    if run.workspace_id != workspace {
        return Ok(None);
    }
    let id = run.id;
    let mut row = ActiveModel::from(run).reset_all();
    // The mark is set while a call is out, so whoever writes its answer does not know of it.
    row.person_gone = NotSet;
    let saved = Entity::update_many()
        .set(row)
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::Id.eq(id))
        .filter(condition)
        .exec_with_returning(txn.conn())
        .await?;
    Ok(saved.into_iter().next())
}
