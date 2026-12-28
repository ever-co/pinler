// SPDX-License-Identifier: Apache-2.0
//! The sources a project imports answers asked before from, where each import stands, and the engines and prompts the
//! imported answers belong to.

use std::collections::HashSet;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::tables::answers::answer;
use crate::tables::kinds::{AnswerSource, EngineKind, PromptSource, SetBy};
use crate::tables::setup::{engine, prompt};
use crate::tables::work::import;

/// The longest code of a failure the table holds.
const LONGEST_FAILURE: usize = 100;

/// The imports of a project, the oldest first.
pub(crate) async fn imports_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Vec<import::Model>, DbErr> {
    import::Entity::find()
        .filter(import::Column::ProjectId.eq(project))
        .order_by_asc(import::Column::CreatedAt)
        .order_by_asc(import::Column::Id)
        .all(txn.conn())
        .await
}

/// One import, whatever its project.
pub(crate) async fn import_row(txn: &TenantTxn, id: Uuid) -> Result<Option<import::Model>, DbErr> {
    import::Entity::find_by_id(id).one(txn.conn()).await
}

/// A source a project starts to import from.
pub(crate) struct NewImport<'a> {
    pub(crate) project: Uuid,
    pub(crate) plugin: &'a str,
    /// The project as the source names it.
    pub(crate) source_project: &'a str,
}

/// Starts an import from its first page.
pub(crate) async fn add_import(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    new: NewImport<'_>,
    now: OffsetDateTime,
) -> Result<import::Model, DbErr> {
    import::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(new.project),
        plugin_id: Set(new.plugin.to_owned()),
        source_project: Set(new.source_project.to_owned()),
        cursor: Set(None),
        imported: Set(0),
        read_at: Set(None),
        failure: Set(None),
        failed_at: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(txn.conn())
    .await
}

/// Stops an import; the answers it brought stay. False when the project has no import of this id.
pub(crate) async fn remove_import(txn: &TenantTxn, project: Uuid, id: Uuid) -> Result<bool, DbErr> {
    let removed = import::Entity::delete_many()
        .filter(import::Column::ProjectId.eq(project))
        .filter(import::Column::Id.eq(id))
        .exec(txn.conn())
        .await?;
    Ok(removed.rows_affected > 0)
}

/// Which of these ids the project keeps an imported answer under already.
pub(crate) async fn kept_already(
    txn: &TenantTxn,
    project: Uuid,
    references: &[String],
) -> Result<HashSet<String>, DbErr> {
    let found: Vec<String> = answer::Entity::find()
        .select_only()
        .column(answer::Column::SourceRef)
        .filter(answer::Column::ProjectId.eq(project))
        .filter(answer::Column::Source.eq(AnswerSource::Imported))
        .filter(answer::Column::SourceRef.is_in(references.iter().cloned()))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(found.into_iter().collect())
}

/// How far a page of the source moved an import on.
pub(crate) struct Moved {
    /// Where the next read starts.
    pub(crate) cursor: Option<String>,
    /// The answers it kept.
    pub(crate) kept: i64,
    /// The source has no page after this one.
    pub(crate) to_the_end: bool,
}

/// Writes where an import stands after a page it read. A read that works ends a failure.
pub(crate) async fn moved_on(
    txn: &TenantTxn,
    row: import::Model,
    moved: Moved,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let imported = row.imported.saturating_add(moved.kept);
    let mut row = import::ActiveModel::from(row);
    row.cursor = Set(moved.cursor);
    row.imported = Set(imported);
    if moved.to_the_end {
        row.read_at = Set(Some(now));
    }
    row.failure = Set(None);
    row.failed_at = Set(None);
    row.updated_at = Set(now);
    row.update(txn.conn()).await?;
    Ok(())
}

/// Writes that a read of the source failed, with its code; it is read again later from the same place.
pub(crate) async fn failed(
    txn: &TenantTxn,
    row: import::Model,
    code: &str,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let code: String = code.chars().take(LONGEST_FAILURE).collect();
    let mut row = import::ActiveModel::from(row);
    row.failure = Set(Some(code));
    row.failed_at = Set(Some(now));
    row.updated_at = Set(now);
    row.update(txn.conn()).await?;
    Ok(())
}

/// The engine an imported answer names.
pub(crate) struct Named<'a> {
    pub(crate) project: Uuid,
    pub(crate) engine: &'a str,
    pub(crate) kind: EngineKind,
    /// The plugin that read the source.
    pub(crate) plugin: &'a str,
}

/// The engine of the project of this name: the one saved under it, else one that only imported answers name, which is
/// off and never asked.
pub(crate) async fn engine_for(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    named: Named<'_>,
    now: OffsetDateTime,
) -> Result<Uuid, DbErr> {
    let found = engine::Entity::find()
        .filter(engine::Column::ProjectId.eq(named.project))
        .filter(engine::Column::EngineKey.eq(named.engine))
        .one(txn.conn())
        .await?;
    if let Some(found) = found {
        return Ok(found.id);
    }
    let id = ids.next();
    engine::ActiveModel {
        id: Set(id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(named.project),
        engine_key: Set(named.engine.to_owned()),
        plugin_id: Set(named.plugin.to_owned()),
        connection_id: Set(None),
        kind: Set(named.kind),
        samples_per_day: Set(1),
        enabled: Set(false),
        paused_until: Set(None),
        imported: Set(true),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(txn.conn())
    .await?;
    Ok(id)
}

/// The prompt an imported answer was asked with.
pub(crate) struct Asked<'a> {
    pub(crate) project: Uuid,
    pub(crate) text: &'a str,
    pub(crate) key: &'a str,
    pub(crate) country: &'a str,
    pub(crate) language: &'a str,
    /// Worked out from the brand's names.
    pub(crate) branded: bool,
}

/// The prompt of the project with these words in this country: the one kept already, else a new one that is off, so
/// importing never starts paid questions.
pub(crate) async fn prompt_for(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    asked: Asked<'_>,
    now: OffsetDateTime,
) -> Result<Uuid, DbErr> {
    let found = prompt::Entity::find()
        .filter(prompt::Column::ProjectId.eq(asked.project))
        .filter(prompt::Column::TextKey.eq(asked.key))
        .filter(prompt::Column::Country.eq(asked.country))
        .one(txn.conn())
        .await?;
    if let Some(found) = found {
        return Ok(found.id);
    }
    let id = ids.next();
    prompt::ActiveModel {
        id: Set(id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(asked.project),
        parent_id: Set(None),
        text: Set(asked.text.to_owned()),
        text_key: Set(asked.key.to_owned()),
        language: Set(asked.language.to_owned()),
        language_set_by: Set(SetBy::Person),
        country: Set(asked.country.to_owned()),
        persona_id: Set(None),
        intent: Set(None),
        intent_set_by: Set(None),
        stage: Set(None),
        stage_set_by: Set(None),
        branded: Set(asked.branded),
        branded_set_by: Set(SetBy::WorkedOut),
        enabled: Set(false),
        source: Set(PromptSource::Imported),
        pool_position: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(txn.conn())
    .await?;
    Ok(id)
}
