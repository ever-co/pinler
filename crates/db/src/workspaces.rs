// SPDX-License-Identifier: Apache-2.0
//! The list of workspaces. Every table with data of workspaces points at it, so it is the first table there is.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::{TableName, WorkspaceName};
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, OnConflict, Table};
use sea_orm::{ActiveValue, TryInsertResult};
use sea_orm_migration::schema::{pk_uuid, text, text_uniq, timestamp_with_time_zone};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, StrDeserializer};
use time::OffsetDateTime;

use crate::connection::Txn;
use crate::migration::{MigrationSet, NoPolicy, TableDecl};

pub(crate) const TABLE: &str = "host_workspaces";

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_workspaces")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    #[sea_orm(unique)]
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}

impl TryFrom<Model> for Workspace {
    type Error = DbErr;

    fn try_from(row: Model) -> Result<Self, DbErr> {
        let name =
            WorkspaceName::parse(row.name).map_err(|error| DbErr::Type(error.to_string()))?;
        Ok(Self {
            id: WorkspaceId(row.id),
            name,
            kind: kind_of(&row.kind)?,
        })
    }
}

/// The word in the column, which is the one of the API. A new kind does not compile until it has a word here.
const fn word_of(kind: WorkspaceKind) -> &'static str {
    match kind {
        WorkspaceKind::Operator => "operator",
        WorkspaceKind::Personal => "personal",
        WorkspaceKind::Team => "team",
        WorkspaceKind::Visitor => "visitor",
        WorkspaceKind::Demo => "demo",
    }
}

fn kind_of(word: &str) -> Result<WorkspaceKind, DbErr> {
    let word: StrDeserializer<'_, ValueError> = word.into_deserializer();
    WorkspaceKind::deserialize(word).map_err(|error| DbErr::Type(error.to_string()))
}

/// Adds a workspace. False: one with this id or this name is there already, and nothing changed.
pub async fn add(txn: &Txn, workspace: &Workspace, now: OffsetDateTime) -> Result<bool, DbErr> {
    let row = ActiveModel {
        id: ActiveValue::Set(workspace.id.uuid()),
        name: ActiveValue::Set(workspace.name.as_str().to_owned()),
        kind: ActiveValue::Set(word_of(workspace.kind).to_owned()),
        created_at: ActiveValue::Set(now),
    };
    let added = Entity::insert(row)
        .on_conflict(OnConflict::new().do_nothing().to_owned())
        .try_insert()
        .exec_without_returning(txn.conn())
        .await?;
    Ok(matches!(added, TryInsertResult::Inserted(1)))
}

/// The workspace with this id.
pub async fn by_id(txn: &Txn, id: WorkspaceId) -> Result<Option<Workspace>, DbErr> {
    let row = Entity::find_by_id(id.uuid()).one(txn.conn()).await?;
    row.map(Workspace::try_from).transpose()
}

/// The workspace of this name.
pub async fn by_name(txn: &Txn, name: &WorkspaceName) -> Result<Option<Workspace>, DbErr> {
    let row = Entity::find()
        .filter(Column::Name.eq(name.as_str()))
        .one(txn.conn())
        .await?;
    row.map(Workspace::try_from).transpose()
}

/// Takes a workspace off the list. It fails while any row still points at it, also one that another transaction added
/// meanwhile: the references make sure that nothing of a workspace outlives it.
pub async fn remove(txn: &Txn, id: WorkspaceId) -> Result<(), DbErr> {
    let gone = Entity::delete_by_id(id.uuid());
    gone.exec(txn.conn()).await.map(drop)
}

/// Those of these workspaces that exist, in no order.
pub async fn by_ids(
    txn: &Txn,
    ids: impl IntoIterator<Item = WorkspaceId>,
) -> Result<Vec<Workspace>, DbErr> {
    let ids = ids.into_iter().map(WorkspaceId::uuid);
    let query = Entity::find().filter(Column::Id.is_in(ids));
    let rows = query.all(txn.conn()).await?;
    rows.into_iter().map(Workspace::try_from).collect()
}

/// Lets those who ask for the same workspace go on one after the other: whoever is second waits here until the transaction
/// of the first one ends, and then sees what it did. For a limit that counts rows of a workspace. Nobody who only writes
/// rows of the workspace waits. False: there is no such workspace.
pub async fn hold(txn: &Txn, id: WorkspaceId) -> Result<bool, DbErr> {
    let held = Entity::update_many()
        .col_expr(Column::Kind, Expr::col(Column::Kind))
        .filter(Column::Id.eq(id.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(held.rows_affected == 1)
}

/// The migrations of the list. The migrator runs them before all others.
pub(crate) fn migration_set() -> MigrationSet {
    let reason = "It is read to find out which workspace a request means.";
    let table = TableDecl::listed(
        TableName::from_static(TABLE),
        NoPolicy::BeforeWorkspace,
        reason,
    )
    .entity(Entity);
    MigrationSet::of_host("core", || vec![Box::new(CreateWorkspaces)], vec![table])
}

struct CreateWorkspaces;

impl MigrationName for CreateWorkspaces {
    fn name(&self) -> &'static str {
        "m0001_workspaces"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateWorkspaces {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let workspaces = Table::create()
            .table(Entity)
            .col(pk_uuid(Column::Id))
            .col(text_uniq(Column::Name))
            .col(text(Column::Kind))
            .col(timestamp_with_time_zone(Column::CreatedAt))
            .to_owned();
        manager.create_table(workspaces).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_survives_its_column() {
        let kinds = [
            WorkspaceKind::Operator,
            WorkspaceKind::Personal,
            WorkspaceKind::Team,
            WorkspaceKind::Visitor,
            WorkspaceKind::Demo,
        ];
        for kind in kinds {
            assert_eq!(kind_of(word_of(kind)).expect("a kind"), kind);
        }
        assert!(kind_of("other").is_err());
    }
}
