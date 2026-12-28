// SPDX-License-Identifier: Apache-2.0
//! How far each module is with the erase of a person: one row for each module that was asked.

use std::collections::BTreeMap;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::{DbErr, Txn, create_workspace_table};
use sea_orm::ActiveValue;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, OnConflict, Table};
use sea_orm_migration::schema::{
    boolean, integer, text, text_null, timestamp_with_time_zone_null, uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use time::OffsetDateTime;

use super::erases::OpenErase;

pub(crate) const TABLE: &str = "host_person_erase_modules";

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_person_erase_modules")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) erase_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) module: String,
    pub(crate) gone_at: Option<OffsetDateTime>,
    pub(crate) is_over: bool,
    pub(crate) failed: i32,
    /// Why it failed the last time, for whoever runs the installation.
    pub(crate) problem: Option<String>,
    pub(crate) next_at: Option<OffsetDateTime>,
    /// Where a person has to look, when the module could not be asked or does not find everything.
    pub(crate) look: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}

/// How far one module is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModuleState {
    /// When everything was gone for the first time.
    pub gone_at: Option<OffsetDateTime>,
    /// Whether it is not asked again.
    pub is_over: bool,
    /// How often it failed since it was last done.
    pub failed: u32,
    /// Why it failed the last time.
    pub problem: Option<String>,
    /// Not again before this time.
    pub next_at: Option<OffsetDateTime>,
    /// Where a person has to look, because the module could not be asked or does not find everything. It stays what it
    /// said then.
    pub look: Option<String>,
}

impl ModuleState {
    /// Whether nobody could ask the module: it is over without having erased anything.
    #[must_use]
    pub const fn was_not_asked(&self) -> bool {
        self.is_over && self.gone_at.is_none()
    }

    /// One that cannot be asked. The sentence tells a person where to look.
    #[must_use]
    pub fn not_asked(look: &str) -> Self {
        Self {
            is_over: true,
            look: Some(look.to_owned()),
            ..Self::default()
        }
    }
}

impl From<Model> for ModuleState {
    fn from(row: Model) -> Self {
        Self {
            gone_at: row.gone_at,
            is_over: row.is_over,
            failed: row.failed.unsigned_abs(),
            problem: row.problem,
            next_at: row.next_at,
            look: row.look,
        }
    }
}

/// Every module that was asked, by its id.
pub(crate) async fn of(
    txn: &Txn,
    workspace: WorkspaceId,
    erase: Uuid,
) -> Result<BTreeMap<String, ModuleState>, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .filter(Column::EraseId.eq(erase))
        .all(txn.conn())
        .await?;
    let states = rows.into_iter();
    Ok(states
        .map(|row| (row.module.clone(), ModuleState::from(row)))
        .collect())
}

/// The same for each of these orders, which are of these workspaces. Naming both lets the database find the rows by their
/// key, beside those of all the orders that are done.
pub(crate) async fn of_each(
    txn: &Txn,
    workspaces: impl Iterator<Item = Uuid>,
    erases: impl Iterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, BTreeMap<String, ModuleState>>, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.is_in(workspaces))
        .filter(Column::EraseId.is_in(erases))
        .all(txn.conn())
        .await?;
    let mut orders: BTreeMap<Uuid, BTreeMap<String, ModuleState>> = BTreeMap::new();
    for row in rows {
        let modules = orders.entry(row.erase_id).or_default();
        modules.insert(row.module.clone(), ModuleState::from(row));
    }
    Ok(orders)
}

/// Writes down how far a module is.
pub async fn note_module(
    txn: &Txn,
    erase: &OpenErase,
    module: &str,
    state: ModuleState,
) -> Result<(), DbErr> {
    let row = ActiveModel {
        workspace_id: ActiveValue::Set(erase.workspace.uuid()),
        erase_id: ActiveValue::Set(erase.id),
        module: ActiveValue::Set(module.to_owned()),
        gone_at: ActiveValue::Set(state.gone_at),
        is_over: ActiveValue::Set(state.is_over),
        failed: ActiveValue::Set(i32::try_from(state.failed).unwrap_or(i32::MAX)),
        problem: ActiveValue::Set(state.problem),
        next_at: ActiveValue::Set(state.next_at),
        look: ActiveValue::Set(state.look),
    };
    let there_already = OnConflict::columns([Column::WorkspaceId, Column::EraseId, Column::Module])
        .update_columns([
            Column::GoneAt,
            Column::IsOver,
            Column::Failed,
            Column::Problem,
            Column::NextAt,
            Column::Look,
        ])
        .to_owned();
    Entity::insert(row)
        .on_conflict(there_already)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

pub(crate) struct CreateEraseModules;

impl MigrationName for CreateEraseModules {
    fn name(&self) -> &'static str {
        "m0006_person_erase_modules"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateEraseModules {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let modules = Table::create()
            .table(Entity)
            .col(uuid(Column::EraseId))
            .col(text(Column::Module))
            .col(timestamp_with_time_zone_null(Column::GoneAt))
            .col(boolean(Column::IsOver))
            .col(integer(Column::Failed))
            .col(text_null(Column::Problem))
            .col(timestamp_with_time_zone_null(Column::NextAt))
            .col(text_null(Column::Look))
            .primary_key(
                Index::create()
                    .col(Column::WorkspaceId)
                    .col(Column::EraseId)
                    .col(Column::Module),
            )
            .to_owned();
        create_workspace_table(manager, modules).await
    }
}
