// SPDX-License-Identifier: Apache-2.0
//! The people who are erased in every module. The row is there before the work starts, and the rows beside it say how far
//! each module is, so what a crash interrupted ends later. Once it is done, the row names nobody any more.

use std::collections::BTreeMap;

use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::TaskName;
use ever_pinler_db::{DbErr, TenantTxn, Txn, create_workspace_table};
use ever_pinler_module_api::{OnePerson, PersonErase};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ConditionalStatement as _, Expr, ExprTrait as _, Index, Table};
use sea_orm::{ActiveValue, FromJsonQueryResult, QueryOrder};
use sea_orm_migration::schema::{
    json_binary, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::erase_modules::{self, ModuleState};

pub(crate) const TABLE: &str = "host_person_erases";

/// The task of the host that asks each module.
pub const ERASES_TASK: TaskName = TaskName::from_static("finish-person-erases");

/// The ids of one person.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Ids(pub(crate) Vec<ContactId>);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_person_erases")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    /// Empty once the order is done.
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) person: Ids,
    /// None: everywhere.
    pub(crate) project_id: Option<Uuid>,
    pub(crate) ordered_at: OffsetDateTime,
    pub(crate) done_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}

/// The erase of a person that is not done yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenErase {
    /// Its id.
    pub id: Uuid,
    /// The workspace of the person.
    pub workspace: WorkspaceId,
    /// Who is erased.
    pub person: OnePerson,
    /// When it was ordered.
    pub ordered_at: OffsetDateTime,
    /// How far the modules are that were asked before, by their ids.
    pub modules: BTreeMap<String, ModuleState>,
}

/// Writes the order down.
pub(crate) async fn place(
    txn: &Txn,
    workspace: WorkspaceId,
    order: PersonErase,
) -> Result<(), DbErr> {
    let PersonErase {
        id,
        person,
        ordered_at,
    } = order;
    let row = ActiveModel {
        id: ActiveValue::Set(id),
        workspace_id: ActiveValue::Set(workspace.uuid()),
        person: ActiveValue::Set(Ids(person.ids)),
        project_id: ActiveValue::Set(person.project.map(|project| project.0)),
        ordered_at: ActiveValue::Set(ordered_at),
        done_at: ActiveValue::Set(None),
    };
    Entity::insert(row)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// One order of the workspace, done or not.
pub(crate) async fn one(txn: &TenantTxn, id: Uuid) -> Result<Option<Model>, DbErr> {
    Entity::find_by_id((txn.scope().workspace().uuid(), id))
        .one(txn.conn())
        .await
}

/// The orders of every workspace that are not done yet, the oldest first.
pub async fn open_erases(txn: &Txn) -> Result<Vec<OpenErase>, DbErr> {
    let rows = Entity::find()
        .filter(Column::DoneAt.is_null())
        .order_by_asc(Column::Id)
        .all(txn.conn())
        .await?;
    let ids = rows.iter().map(|row| row.id);
    let workspaces = rows.iter().map(|row| row.workspace_id);
    let mut modules = erase_modules::of_each(txn, workspaces, ids).await?;
    let open = rows.into_iter().map(|row| OpenErase {
        modules: modules.remove(&row.id).unwrap_or_default(),
        id: row.id,
        workspace: WorkspaceId(row.workspace_id),
        person: OnePerson {
            ids: row.person.0,
            project: row.project_id.map(ProjectId),
            before: None,
        },
        ordered_at: row.ordered_at,
    });
    Ok(open.collect())
}

/// Writes down that nothing about the person is left, and forgets who it was.
pub async fn finish_erase(txn: &Txn, erase: &OpenErase, now: OffsetDateTime) -> Result<(), DbErr> {
    let done = ActiveModel {
        person: ActiveValue::Set(Ids::default()),
        done_at: ActiveValue::Set(Some(now)),
        ..Default::default()
    };
    Entity::update_many()
        .set(done)
        .filter(Column::Id.eq(erase.id))
        .filter(Column::WorkspaceId.eq(erase.workspace.uuid()))
        .exec(txn.conn())
        .await
        .map(drop)
}

pub(crate) struct CreateErases;

impl MigrationName for CreateErases {
    fn name(&self) -> &'static str {
        "m0005_person_erases"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateErases {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let erases = Table::create()
            .table(Entity)
            .col(uuid(Column::Id))
            .col(json_binary(Column::Person))
            .col(uuid_null(Column::ProjectId))
            .col(timestamp_with_time_zone(Column::OrderedAt))
            .col(timestamp_with_time_zone_null(Column::DoneAt))
            .primary_key(Index::create().col(Column::WorkspaceId).col(Column::Id))
            .to_owned();
        create_workspace_table(manager, erases).await?;
        // The task asks for them every minute, and the ones that are done stay.
        let open = Index::create()
            .name("host_person_erases_open")
            .table(Entity)
            .col(Column::Id)
            .and_where(Expr::col(Column::DoneAt).is_null())
            .to_owned();
        manager.create_index(open).await
    }
}
