// SPDX-License-Identifier: Apache-2.0
//! What people chose for one project: what it is for, which areas stand in its menu, and which parts are on in it.
//!
//! No row is the usual case. A project without one shows every area it had before there was a choice, and every part
//! that is on for its workspace is on in it. The id of a project has no reference: the list of projects belongs to a
//! module, and a project that is not there simply finds nothing here.

pub(crate) mod areas;
pub(crate) mod menus;
pub(crate) mod parts;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, TenantTxn, Txn, WORKSPACE_COLUMN, move_rows};
use sea_orm::ConnectionTrait as _;
use sea_orm::sea_query::{Alias, Expr, ExprTrait as _, Query};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use uuid::Uuid;

use crate::records::SavedProject;

/// The tables, each with the columns that name a row beside the workspace.
const KEYS: [(&str, &[&str]); 3] = [
    (menus::TABLE, &["project_id"]),
    (areas::TABLE, &["project_id", "area"]),
    (parts::TABLE, &["project_id", "part"]),
];

/// The names of the tables.
pub(crate) fn tables() -> impl Iterator<Item = TableName> {
    KEYS.iter().map(|(table, _)| TableName::from_static(table))
}

/// What names a row of one of the tables beside the workspace. None: it is another table.
pub(crate) fn key_of(table: &TableName) -> Option<&'static [&'static str]> {
    let mut keys = KEYS.iter();
    let (_, key) = keys.find(|(name, _)| *name == table.as_str())?;
    Some(key)
}

pub(crate) fn declared() -> [TableDecl; 3] {
    let of = |name| TableDecl::workspace(TableName::from_static(name));
    [
        of(menus::TABLE).entity(menus::Entity),
        of(areas::TABLE).entity(areas::Entity),
        of(parts::TABLE).entity(parts::Entity),
    ]
}

/// Everything somebody chose for a project.
pub(crate) async fn saved(txn: &TenantTxn, project: Uuid) -> Result<SavedProject, DbErr> {
    Ok(SavedProject {
        start: menus::of(txn, project).await?,
        areas: areas::of(txn, project).await?,
        parts: parts::of(txn, project).await?,
    })
}

/// The choices go along with their projects. Where the target chose something for the same project, it keeps its own.
pub(crate) async fn relocate(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
    for (table, key) in KEYS {
        let of = |workspace: WorkspaceId| Expr::col(WORKSPACE_COLUMN).eq(workspace.uuid());
        let theirs = Query::select()
            .columns(key.iter().copied())
            .from(Alias::new(table))
            .and_where(of(to))
            .to_owned();
        let key = key.iter().map(|column| Expr::col(*column));
        let twins = Query::delete()
            .from_table(Alias::new(table))
            .and_where(of(from))
            .and_where(Expr::tuple(key).in_subquery(theirs))
            .to_owned();
        txn.conn().execute(&twins).await?;
        move_rows(txn, &TableName::from_static(table), from, to).await?;
    }
    Ok(())
}

pub(crate) struct CreateProjects;

impl MigrationName for CreateProjects {
    fn name(&self) -> &'static str {
        "m0007_projects"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateProjects {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        menus::create(manager).await?;
        areas::create(manager).await?;
        parts::create(manager).await
    }
}
