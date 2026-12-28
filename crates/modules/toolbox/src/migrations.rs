// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, NoPolicy, TableDecl, create_workspace_table};
use sea_orm::ConnectionTrait as _;
use sea_orm::sea_query::{Check, Expr, Index, Table};
use sea_orm_migration::schema::{
    big_integer_null, blob_null, boolean, date, double, double_null, integer, json_binary,
    json_binary_null, pk_uuid, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::budgets::table as budget;
use crate::connections::table as connection;
use crate::own::table as own;
use crate::people::table as people;
use crate::rates::table as rate;
use crate::recipes::table as recipe_run;
use crate::runs::table::{Column, Entity};

/// The runs of tools.
pub(crate) const RUNS: TableName = TableName::from_static("toolbox_runs");
/// The budgets of workspaces and their keys.
pub(crate) const BUDGETS: TableName = TableName::from_static("toolbox_budgets");
/// The services workspaces describe themselves.
pub(crate) const OWN_SERVICES: TableName = TableName::from_static("toolbox_own_services");
/// The runs of recipes.
pub(crate) const RECIPE_RUNS: TableName = TableName::from_static("toolbox_recipe_runs");
/// Each time an owner turned people search on or off.
pub(crate) const PEOPLE_SWITCHES: TableName = TableName::from_static("toolbox_people_switches");
/// What workspaces filled in to connect services.
pub(crate) const CONNECTIONS: TableName = TableName::from_static("toolbox_connections");
/// What a euro and a pound are worth in US dollars.
pub(crate) const RATES: TableName = TableName::from_static("toolbox_rates");

pub(crate) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(RUNS).entity(Entity),
        TableDecl::workspace(BUDGETS).entity(budget::Entity),
        TableDecl::workspace(OWN_SERVICES).entity(own::Entity),
        TableDecl::workspace(RECIPE_RUNS).entity(recipe_run::Entity),
        TableDecl::workspace(PEOPLE_SWITCHES).entity(people::Entity),
        TableDecl::workspace(CONNECTIONS).entity(connection::Entity),
        TableDecl::listed(
            RATES,
            NoPolicy::Installation,
            "The rates of the day are the same for every workspace.",
        )
        .entity(rate::Entity),
    ]
}

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreateRuns),
        Box::new(AddTries),
        Box::new(CreateBudgets),
        Box::new(CreateOwnServices),
        Box::new(CreateRecipeRuns),
        Box::new(AddHolds),
        Box::new(CreateRates),
        Box::new(CreatePeopleSwitches),
        Box::new(CreateConnections),
        Box::new(AddConnectionKeys),
        Box::new(AddRequests),
        Box::new(AddCalls),
        Box::new(AddErased),
        Box::new(AddNotKept),
    ]
}

/// What a workspace filled in to connect a service, one row per service.
struct CreateConnections;

impl MigrationName for CreateConnections {
    fn name(&self) -> &'static str {
        "m0009_connections"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateConnections {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use connection::Column as C;
        let connections = Table::create()
            .table(connection::Entity)
            .col(pk_uuid(C::Id))
            .col(text(C::Service))
            .col(json_binary(C::Open))
            .col(text(C::ChangedBy))
            .col(timestamp_with_time_zone(C::ChangedAt))
            .to_owned();
        create_workspace_table(manager, connections).await?;
        let one_each = Index::create()
            .name("toolbox_connections_one_each")
            .table(connection::Entity)
            .col(C::WorkspaceId)
            .col(C::Service)
            .unique()
            .to_owned();
        manager.create_index(one_each).await
    }
}

/// The switch of people search, one row per change.
struct CreatePeopleSwitches;

impl MigrationName for CreatePeopleSwitches {
    fn name(&self) -> &'static str {
        "m0008_people_switches"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePeopleSwitches {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use people::Column as C;
        let switches = Table::create()
            .table(people::Entity)
            .col(pk_uuid(C::Id))
            .col(boolean(C::TurnedOn))
            .col(text_null(C::Purpose))
            .col(text(C::ChangedBy))
            .col(timestamp_with_time_zone(C::ChangedAt))
            .check(Check::named(
                "toolbox_people_switches_purpose",
                Expr::cust("NOT turned_on OR purpose IS NOT NULL"),
            ))
            .to_owned();
        create_workspace_table(manager, switches).await?;
        let latest = Index::create()
            .name("toolbox_people_switches_latest")
            .table(people::Entity)
            .col(C::WorkspaceId)
            .col(C::ChangedAt)
            .to_owned();
        manager.create_index(latest).await
    }
}

/// The rates of the day, for the whole installation.
struct CreateRates;

impl MigrationName for CreateRates {
    fn name(&self) -> &'static str {
        "m0007_rates"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateRates {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let rates = Table::create()
            .table(rate::Entity)
            .col(text(rate::Column::Currency).primary_key())
            .col(double(rate::Column::Usd))
            .col(date(rate::Column::Day))
            .col(timestamp_with_time_zone(rate::Column::ReadAt))
            .to_owned();
        manager.create_table(rates).await
    }
}

/// What a run holds against the budgets while it goes on.
struct AddHolds;

impl MigrationName for AddHolds {
    fn name(&self) -> &'static str {
        "m0006_run_holds"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddHolds {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let holds = Table::alter()
            .table(Entity)
            .add_column(double_null(Column::HeldUsd))
            .to_owned();
        manager.alter_table(holds).await
    }
}

struct CreateRecipeRuns;

impl MigrationName for CreateRecipeRuns {
    fn name(&self) -> &'static str {
        "m0005_recipe_runs"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateRecipeRuns {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use recipe_run::Column as C;
        let runs = Table::create()
            .table(recipe_run::Entity)
            .col(pk_uuid(C::Id))
            .col(text(C::Recipe))
            .col(json_binary(C::Input))
            .col(boolean(C::Sample))
            .col(text(C::State))
            .col(integer(C::Step))
            .col(integer(C::Item))
            .col(json_binary(C::Steps))
            .col(uuid_null(C::Waiting))
            .col(json_binary(C::Runs))
            .col(integer(C::Calls))
            .col(double(C::CostUsd))
            .col(double_null(C::MostUsd))
            .col(json_binary_null(C::Result))
            .col(json_binary(C::Notes))
            .col(text_null(C::Error))
            .col(text(C::StartedBy))
            .col(timestamp_with_time_zone(C::StartedAt))
            .col(timestamp_with_time_zone_null(C::FinishedAt))
            .col(timestamp_with_time_zone(C::KeepUntil))
            .check(Check::named(
                "toolbox_recipe_runs_state",
                Expr::cust("state IN ('working', 'done', 'failed')"),
            ))
            .to_owned();
        create_workspace_table(manager, runs).await?;
        let newest = Index::create()
            .name("toolbox_recipe_runs_newest")
            .table(recipe_run::Entity)
            .col(C::WorkspaceId)
            .col(C::StartedAt)
            .to_owned();
        manager.create_index(newest).await
    }
}

struct CreateOwnServices;

impl MigrationName for CreateOwnServices {
    fn name(&self) -> &'static str {
        "m0004_own_services"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateOwnServices {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let services = Table::create()
            .table(own::Entity)
            .col(pk_uuid(own::Column::Id))
            .col(text(own::Column::Service))
            .col(json_binary(own::Column::Files))
            .col(timestamp_with_time_zone(own::Column::ChangedAt))
            .col(text(own::Column::ChangedBy))
            .to_owned();
        create_workspace_table(manager, services).await?;
        let one_each = Index::create()
            .name("toolbox_own_services_one_each")
            .table(own::Entity)
            .col(own::Column::WorkspaceId)
            .col(own::Column::Service)
            .unique()
            .to_owned();
        manager.create_index(one_each).await
    }
}

struct CreateBudgets;

impl MigrationName for CreateBudgets {
    fn name(&self) -> &'static str {
        "m0003_budgets"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateBudgets {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let budgets = Table::create()
            .table(budget::Entity)
            .col(pk_uuid(budget::Column::Id))
            .col(text(budget::Column::Holder))
            .col(double_null(budget::Column::DayUsd))
            .col(double_null(budget::Column::MonthUsd))
            .col(timestamp_with_time_zone(budget::Column::ChangedAt))
            .col(text(budget::Column::ChangedBy))
            .check(Check::named(
                "toolbox_budgets_holder",
                Expr::cust("holder = 'workspace' OR holder LIKE 'key:%'"),
            ))
            .to_owned();
        create_workspace_table(manager, budgets).await?;
        let one_each = Index::create()
            .name("toolbox_budgets_one_each")
            .table(budget::Entity)
            .col(budget::Column::WorkspaceId)
            .col(budget::Column::Holder)
            .unique()
            .to_owned();
        manager.create_index(one_each).await
    }
}

struct CreateRuns;

/// What a run of a job tried before the tool that answered, and what it may still try.
struct AddTries;

impl MigrationName for AddTries {
    fn name(&self) -> &'static str {
        "m0002_run_tries"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddTries {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let none = || Expr::cust("'[]'::jsonb");
        let tries = Table::alter()
            .table(Entity)
            .add_column(json_binary(Column::Tried).default(none()))
            .add_column(json_binary(Column::NextTools).default(none()))
            .add_column(json_binary(Column::LeftOut).default(none()))
            .add_column(double_null(Column::MostUsd))
            .to_owned();
        manager.alter_table(tries).await
    }
}

impl MigrationName for CreateRuns {
    fn name(&self) -> &'static str {
        "m0001_runs"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateRuns {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let states = "state IN ('working', 'found', 'nothing', 'failed')";
        let runs = Table::create()
            .table(Entity)
            .col(pk_uuid(Column::Id))
            .col(text(Column::Tool))
            .col(text_null(Column::Job))
            .col(text(Column::Service))
            .col(text(Column::Key))
            .col(text(Column::StartedBy))
            .col(text(Column::State))
            .col(json_binary(Column::Input))
            .col(json_binary_null(Column::Result))
            .col(big_integer_null(Column::Rows))
            .col(json_binary_null(Column::Total))
            .col(json_binary_null(Column::Next))
            .col(json_binary_null(Column::Raw))
            .col(double_null(Column::CostUsd))
            .col(json_binary(Column::Cost))
            .col(integer(Column::Calls))
            .col(text_null(Column::Work))
            .col(text_null(Column::ErrorCode))
            .col(text_null(Column::Error))
            .col(boolean(Column::Personal))
            .col(timestamp_with_time_zone(Column::StartedAt))
            .col(timestamp_with_time_zone_null(Column::FinishedAt))
            .col(timestamp_with_time_zone(Column::KeepUntil))
            .check(Check::named("toolbox_runs_state", Expr::cust(states)))
            .check(Check::named(
                "toolbox_runs_key",
                Expr::cust("key IN ('none', 'own')"),
            ))
            .check(Check::named(
                "toolbox_runs_raw",
                Expr::cust("raw IS NULL OR key = 'own'"),
            ))
            .to_owned();
        create_workspace_table(manager, runs).await?;
        let newest_first = Index::create()
            .name("toolbox_runs_in_order")
            .table(Entity)
            .col(Column::WorkspaceId)
            .col(Column::StartedAt)
            .col(Column::Id)
            .to_owned();
        manager.create_index(newest_first).await?;
        let ending = Index::create()
            .name("toolbox_runs_ending")
            .table(Entity)
            .col(Column::KeepUntil)
            .to_owned();
        manager.create_index(ending).await
    }
}

/// The keys of a connection, sealed.
struct AddConnectionKeys;

impl MigrationName for AddConnectionKeys {
    fn name(&self) -> &'static str {
        "m0010_connection_keys"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddConnectionKeys {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let keys = Table::alter()
            .table(connection::Entity)
            .add_column(blob_null(connection::Column::SealedKeys))
            .to_owned();
        manager.alter_table(keys).await
    }
}

/// The fields of an answer that whoever asked for the run does not want.
struct AddNotKept;

impl MigrationName for AddNotKept {
    fn name(&self) -> &'static str {
        "m0014_not_kept"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddNotKept {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let not_kept = Table::alter()
            .table(Entity)
            .add_column(json_binary(Column::NotKept).default(Expr::cust("'[]'::jsonb")))
            .to_owned();
        manager.alter_table(not_kept).await
    }
}

/// The state of a run whose content is gone, and the mark of a run that goes on for a person who is erased.
struct AddErased;

impl MigrationName for AddErased {
    fn name(&self) -> &'static str {
        "m0013_erased_runs"
    }
}

const STATES_WITH_ERASED: &str = "ALTER TABLE toolbox_runs DROP CONSTRAINT toolbox_runs_state, \
    ADD CONSTRAINT toolbox_runs_state CHECK (state IN ('working', 'found', 'nothing', 'failed', 'erased'))";

#[async_trait::async_trait]
impl MigrationTrait for AddErased {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mark = Table::alter()
            .table(Entity)
            .add_column(boolean(Column::PersonGone).default(false))
            .to_owned();
        manager.alter_table(mark).await?;
        let connection = manager.get_connection();
        connection.execute_unprepared(STATES_WITH_ERASED).await?;
        Ok(())
    }
}

/// How far the calls of a run are: whether one is out, when the last one was made, until when the service may work, and
/// how often the run was written.
struct AddCalls;

impl MigrationName for AddCalls {
    fn name(&self) -> &'static str {
        "m0012_run_calls"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddCalls {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let calls = Table::alter()
            .table(Entity)
            .add_column(integer(Column::Writes).default(0))
            .add_column(boolean(Column::IsAsking).default(false))
            .add_column(timestamp_with_time_zone_null(Column::AskedAt))
            .add_column(timestamp_with_time_zone_null(Column::WorkUntil))
            .to_owned();
        manager.alter_table(calls).await
    }
}

/// What another module says of the run it asks for: its key, its project and the record it is for.
struct AddRequests;

impl MigrationName for AddRequests {
    fn name(&self) -> &'static str {
        "m0011_run_requests"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddRequests {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let requests = Table::alter()
            .table(Entity)
            .add_column(text_null(Column::RequestKey))
            .add_column(uuid_null(Column::ProjectId))
            .add_column(json_binary_null(Column::WhatFor))
            .to_owned();
        manager.alter_table(requests).await?;
        let one_run_a_key = Index::create()
            .name("toolbox_runs_request")
            .table(Entity)
            .col(Column::WorkspaceId)
            .col(Column::RequestKey)
            .unique()
            .to_owned();
        manager.create_index(one_run_a_key).await
    }
}
