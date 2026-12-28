// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.

use ever_pinler_db::{DbErr, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{Check, Expr, ForeignKey, ForeignKeyAction, ForeignKeyCreateStatement};
use sea_orm::sea_query::{Index, IntoIden, Table};
use sea_orm_migration::schema::{
    integer, pk_uuid, text, text_null, timestamp_with_time_zone, timestamp_with_time_zone_null,
    uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{index, ownership, problem, project};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateProjects), Box::new(GiveTimeZones)]
}

struct CreateProjects;

impl MigrationName for CreateProjects {
    fn name(&self) -> &'static str {
        "m0001_projects"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateProjects {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_projects(manager).await?;
        create_index(manager).await?;
        create_ownership(manager).await?;
        create_problems(manager).await
    }
}

struct GiveTimeZones;

impl MigrationName for GiveTimeZones {
    fn name(&self) -> &'static str {
        "m0002_time_zones"
    }
}

/// The projects from before go by UTC.
#[async_trait::async_trait]
impl MigrationTrait for GiveTimeZones {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let projects = Table::alter()
            .table(project::Entity)
            .add_column(text_null(project::Column::TimeZone))
            .to_owned();
        manager.alter_table(projects).await
    }
}

async fn create_projects(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let projects = Table::create()
        .table(project::Entity)
        .col(pk_uuid(project::Column::Id))
        .col(text(project::Column::Name))
        .col(text(project::Column::Domain))
        .col(text(project::Column::Market))
        .col(text(project::Column::Language))
        .col(timestamp_with_time_zone(project::Column::CreatedAt))
        .check(limit(
            "projects_projects_name",
            "char_length(name) BETWEEN 1 AND 160",
        ))
        .check(limit(
            "projects_projects_domain",
            "char_length(domain) BETWEEN 3 AND 253 AND domain !~ '[A-Z/:[:space:]]'",
        ))
        .check(limit("projects_projects_market", "market ~ '^[A-Z]{2}$'"))
        .check(limit(
            "projects_projects_language",
            "language ~ '^[a-z]{2,3}(-[A-Z]{2})?$'",
        ))
        .to_owned();
    create_workspace_table(manager, projects).await?;
    let in_order = Index::create()
        .name("projects_projects_in_order")
        .table(project::Entity)
        .col(project::Column::WorkspaceId)
        .col(project::Column::CreatedAt)
        .col(project::Column::Id)
        .to_owned();
    manager.create_index(in_order).await
}

async fn create_index(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_workspace = reference_to_workspace("projects_index");
    let index = Table::create()
        .table(index::Entity)
        .col(pk_uuid(index::Column::ProjectId))
        .col(uuid(index::Column::WorkspaceId))
        .col(timestamp_with_time_zone_null(index::Column::LookAgainAt))
        .foreign_key(&mut of_workspace)
        .foreign_key(&mut to_project(index::Entity, index::Column::ProjectId))
        .to_owned();
    manager.create_table(index).await?;
    let in_turn = Index::create()
        .name("projects_index_look_again")
        .table(index::Entity)
        .col(index::Column::LookAgainAt)
        .to_owned();
    manager.create_index(in_turn).await
}

async fn create_ownership(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let ownership = Table::create()
        .table(ownership::Entity)
        .col(pk_uuid(ownership::Column::ProjectId))
        .col(text(ownership::Column::Token))
        .col(text_null(ownership::Column::Method))
        .col(timestamp_with_time_zone_null(ownership::Column::ProvenAt))
        .col(timestamp_with_time_zone_null(ownership::Column::SeenAt))
        .col(timestamp_with_time_zone_null(ownership::Column::CheckedAt))
        .col(timestamp_with_time_zone_null(ownership::Column::AskedAt))
        .col(timestamp_with_time_zone(ownership::Column::CreatedAt))
        .foreign_key(&mut to_project(
            ownership::Entity,
            ownership::Column::ProjectId,
        ))
        .check(limit(
            "projects_ownership_token",
            "token ~ '^[A-Za-z0-9_-]{24}$'",
        ))
        .check(limit(
            "projects_ownership_method",
            "method IN ('dns', 'meta')",
        ))
        .check(limit(
            "projects_ownership_proof",
            "num_nulls(method, proven_at, seen_at) IN (0, 3) AND (proven_at IS NULL OR checked_at IS NOT NULL)",
        ))
        .to_owned();
    create_workspace_table(manager, ownership).await?;
    let by_workspace = Index::create()
        .name("projects_ownership_by_workspace")
        .table(ownership::Entity)
        .col(ownership::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

async fn create_problems(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut its_place = Index::create()
        .primary()
        .name("projects_ownership_problems_pkey")
        .col(problem::Column::ProjectId)
        .col(problem::Column::Position)
        .to_owned();
    let mut of_ownership = ForeignKey::create()
        .name("projects_ownership_problems_ownership")
        .from(problem::Entity, problem::Column::ProjectId)
        .to(ownership::Entity, ownership::Column::ProjectId)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned();
    let problems = Table::create()
        .table(problem::Entity)
        .col(uuid(problem::Column::ProjectId))
        .col(integer(problem::Column::Position))
        .col(text(problem::Column::Text))
        .primary_key(&mut its_place)
        .foreign_key(&mut of_ownership)
        .check(limit(
            "projects_ownership_problems_position",
            "position >= 0",
        ))
        .to_owned();
    create_workspace_table(manager, problems).await?;
    let by_workspace = Index::create()
        .name("projects_ownership_problems_by_workspace")
        .table(problem::Entity)
        .col(problem::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

/// A row about a project goes with it.
fn to_project<T: IntoIden + Copy>(table: T, column: impl IntoIden) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(format!("{}_project", table.into_iden()))
        .from(table, column)
        .to(project::Entity, project::Column::Id)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned()
}

/// A rule of the database, in its own words.
fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}
