// SPDX-License-Identifier: Apache-2.0
//! Making, renaming, archiving and deleting templates.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{QuerySelect as _, SqlErr};
use time::OffsetDateTime;

use crate::tables::kinds::StoredKind;
use crate::tables::{approval, item, text, version};
use crate::texts::StoredWords;

use super::name_key;

/// A template that is made. Its texts come after it.
#[derive(Debug, Clone)]
pub(crate) struct NewItem {
    pub(crate) id: Uuid,
    pub(crate) project: ProjectId,
    pub(crate) kind: StoredKind,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) goal: Option<String>,
    pub(crate) language: String,
    /// The template it was copied from, or another place it comes from.
    pub(crate) origin: Option<Json>,
}

/// What changes about a template. Nothing: it stays.
#[expect(
    clippy::option_option,
    reason = "a goal left out stays as it is, and none takes it away"
)]
#[derive(Debug, Clone, Default)]
pub(crate) struct Changes {
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) goal: Option<Option<String>>,
    pub(crate) language: Option<String>,
}

/// Who changes something, and when.
#[derive(Debug, Clone)]
pub(crate) struct Moment {
    pub(crate) by: Json,
    pub(crate) at: OffsetDateTime,
}

/// What became of a change.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Changed {
    Done,
    /// Somebody else changed it since it was read.
    Meanwhile,
    /// Another template has the name.
    NameInUse,
}

/// Adds templates. `false`: a name is in use, and the transaction is over.
pub(crate) async fn create(
    txn: &TenantTxn,
    items: Vec<NewItem>,
    moment: &Moment,
) -> Result<bool, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let rows = items.into_iter().map(|new| item::ActiveModel {
        workspace_id: Set(workspace),
        id: Set(new.id),
        project_id: Set(new.project.uuid()),
        kind: Set(new.kind),
        name_key: Set(name_key(&new.name)),
        name: Set(new.name),
        description: Set(new.description),
        goal: Set(new.goal),
        language: Set(new.language),
        owner_kind: Set(None),
        owner_id: Set(None),
        origin: Set(new.origin),
        revision: Set(1),
        archived_at: Set(None),
        created_by: Set(moment.by.clone()),
        created_at: Set(moment.at),
        changed_by: Set(moment.by.clone()),
        changed_at: Set(moment.at),
    });
    let added = item::Entity::insert_many(rows).exec_without_returning(txn.conn());
    match added.await {
        Ok(_) => Ok(true),
        Err(error) if is_taken(&error) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Begins the text of a template in a language: a draft without a word.
pub(crate) async fn begin_draft(
    txn: &TenantTxn,
    item: Uuid,
    language: String,
    moment: &Moment,
) -> Result<(), DbErr> {
    let nothing = StoredWords::empty()?;
    let draft = text::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        item_id: Set(item),
        language: Set(language),
        size: Set(nothing.size()),
        subject: Set(nothing.subject),
        preview: Set(nothing.preview),
        blocks: Set(nothing.blocks),
        revision: Set(1),
        approved_version_id: Set(None),
        asked_version_id: Set(None),
        made_from_version_id: Set(None),
        suggested_by: Set(None),
        changed_by: Set(moment.by.clone()),
        changed_at: Set(moment.at),
    };
    let added = text::Entity::insert(draft);
    added.exec_without_returning(txn.conn()).await?;
    Ok(())
}

/// Changes a template that still stands at the revision somebody read.
pub(crate) async fn change(
    txn: &TenantTxn,
    row: &item::Model,
    read: i32,
    changes: Changes,
    moment: &Moment,
) -> Result<Changed, DbErr> {
    let mut values = item::ActiveModel {
        changed_by: Set(moment.by.clone()),
        changed_at: Set(moment.at),
        ..Default::default()
    };
    if let Some(name) = changes.name {
        values.name_key = Set(name_key(&name));
        values.name = Set(name);
    }
    if let Some(description) = changes.description {
        values.description = Set(description);
    }
    if let Some(goal) = changes.goal {
        values.goal = Set(goal);
    }
    if let Some(language) = changes.language {
        values.language = Set(language);
    }
    let renewed = item::Entity::update_many()
        .set(values)
        .col_expr(
            item::Column::Revision,
            Expr::col(item::Column::Revision).add(1),
        )
        .filter(item::Column::WorkspaceId.eq(row.workspace_id))
        .filter(item::Column::Id.eq(row.id))
        .filter(item::Column::Revision.eq(read));
    match renewed.exec(txn.conn()).await {
        Ok(done) if done.rows_affected == 1 => Ok(Changed::Done),
        Ok(_) => Ok(Changed::Meanwhile),
        Err(error) if is_taken(&error) => Ok(Changed::NameInUse),
        Err(error) => Err(error),
    }
}

/// What became of templates that are archived or brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Archived {
    Done,
    /// A template in use has the name of one that comes back.
    NameInUse,
}

/// Takes templates out of the lists. One that is archived already stays as it is.
pub(crate) async fn archive(
    txn: &TenantTxn,
    ids: &[Uuid],
    moment: &Moment,
) -> Result<Archived, DbErr> {
    set_archived(txn, ids, Some(moment.at), moment).await
}

/// Brings archived templates back.
pub(crate) async fn restore(
    txn: &TenantTxn,
    ids: &[Uuid],
    moment: &Moment,
) -> Result<Archived, DbErr> {
    set_archived(txn, ids, None, moment).await
}

async fn set_archived(
    txn: &TenantTxn,
    ids: &[Uuid],
    archived_at: Option<OffsetDateTime>,
    moment: &Moment,
) -> Result<Archived, DbErr> {
    let stands_otherwise = if archived_at.is_some() {
        item::Column::ArchivedAt.is_null()
    } else {
        item::Column::ArchivedAt.is_not_null()
    };
    let values = item::ActiveModel {
        archived_at: Set(archived_at),
        changed_by: Set(moment.by.clone()),
        changed_at: Set(moment.at),
        ..Default::default()
    };
    let changed = item::Entity::update_many()
        .set(values)
        .col_expr(
            item::Column::Revision,
            Expr::col(item::Column::Revision).add(1),
        )
        .filter(item::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(item::Column::Id.is_in(ids.iter().copied()))
        .filter(stands_otherwise);
    match changed.exec(txn.conn()).await {
        Ok(_) => Ok(Archived::Done),
        Err(error) if is_taken(&error) => Ok(Archived::NameInUse),
        Err(error) => Err(error),
    }
}

/// Whether nobody changed a template, wrote in it or saved a version of it since it was made. The template is held.
pub(crate) async fn is_as_made(txn: &TenantTxn, row: &item::Model) -> Result<bool, DbErr> {
    // Each save of a text notes itself on its template.
    if row.revision > 1 || row.changed_at != row.created_at {
        return Ok(false);
    }
    let saved = version::Entity::find()
        .filter(version::Column::WorkspaceId.eq(row.workspace_id))
        .filter(version::Column::ItemId.eq(row.id));
    Ok(saved.count(txn.conn()).await? == 0)
}

/// Deletes a template with its drafts. `false`: a version of it had a yes, so its history stays. The template is held, or
/// a yes comes in between.
///
/// Its saved versions go with it, and so make room.
pub(crate) async fn delete(txn: &TenantTxn, row: &item::Model) -> Result<bool, DbErr> {
    let versions = version::Entity::find()
        .select_only()
        .column(version::Column::Id)
        .filter(version::Column::WorkspaceId.eq(row.workspace_id))
        .filter(version::Column::ItemId.eq(row.id));
    let approved = approval::Entity::find()
        .filter(approval::Column::WorkspaceId.eq(row.workspace_id))
        .filter(approval::Column::VersionId.in_subquery(sea_orm::QueryTrait::into_query(versions)))
        .count(txn.conn())
        .await?;
    if approved > 0 {
        return Ok(false);
    }
    version::Entity::delete_many()
        .filter(version::Column::WorkspaceId.eq(row.workspace_id))
        .filter(version::Column::ItemId.eq(row.id))
        .exec(txn.conn())
        .await?;
    text::Entity::delete_many()
        .filter(text::Column::WorkspaceId.eq(row.workspace_id))
        .filter(text::Column::ItemId.eq(row.id))
        .exec(txn.conn())
        .await?;
    item::Entity::delete_many()
        .filter(item::Column::WorkspaceId.eq(row.workspace_id))
        .filter(item::Column::Id.eq(row.id))
        .exec(txn.conn())
        .await?;
    Ok(true)
}

fn is_taken(error: &DbErr) -> bool {
    matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_)))
}
