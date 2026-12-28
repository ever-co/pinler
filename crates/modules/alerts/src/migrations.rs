// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.
//!
//! A rule and an alert hold data of a workspace, each with its id first and its two times last. A project and a run
//! live in other modules, so they are plain ids. The list of enabled rules has no row policy: a task of the server reads
//! it for every workspace, and it holds ids, a kind and a time only.

use ever_pinler_db::{DbErr, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{
    Alias, Check, ColumnDef, ColumnType, Expr, ForeignKey, ForeignKeyAction, Index,
    IndexCreateStatement, Table, TableCreateStatement,
};
use sea_orm_migration::schema::{
    array_null, boolean, integer, integer_null, pk_uuid, text, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{ENABLED, ENTRIES, RULES};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreateTables),
        Box::new(ForOnePerson),
        Box::new(Details),
    ]
}

/// The states of a delivery.
const DELIVERY: &str =
    "delivery IN ('queued', 'delivering', 'delivered', 'partly-delivered', 'failed', 'suppressed')";
/// The name of a kind of alert, and of a channel: lower-case words joined by hyphens.
const NAME: &str = "~ '^[a-z][a-z0-9-]{0,63}$'";

struct CreateTables;

impl MigrationName for CreateTables {
    fn name(&self) -> &'static str {
        "m0001_tables"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateTables {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        make(manager, rules()).await?;
        index(
            manager,
            RULES,
            "once",
            &["workspace_id", "project_id", "kind", "channel"],
            true,
        )
        .await?;
        index(
            manager,
            RULES,
            "newest",
            &["workspace_id", "project_id", "created_at", "id"],
            false,
        )
        .await?;
        make(manager, entries()).await?;
        index(
            manager,
            ENTRIES,
            "of_run",
            &["workspace_id", "rule_id", "run_id"],
            true,
        )
        .await?;
        index(
            manager,
            ENTRIES,
            "of_event",
            &["workspace_id", "rule_id", "event_id"],
            true,
        )
        .await?;
        index(
            manager,
            ENTRIES,
            "newest",
            &["workspace_id", "project_id", "created_at", "id"],
            false,
        )
        .await?;
        manager.create_table(enabled()).await?;
        index(
            manager,
            ENABLED,
            "of_kind",
            &["kind", "workspace_id", "project_id"],
            false,
        )
        .await?;
        index(manager, ENABLED, "of_workspace", &["workspace_id"], false).await
    }
}

/// An alert may be for one person: a comment that asks for them.
struct ForOnePerson;

impl MigrationName for ForOnePerson {
    fn name(&self) -> &'static str {
        "m0002_for_one_person"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for ForOnePerson {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let person = Table::alter()
            .table(Alias::new(ENTRIES))
            .add_column(uuid_null(Alias::new("person_id")))
            .to_owned();
        manager.alter_table(person).await
    }
}

/// What an alert says beyond its headline.
struct Details;

impl MigrationName for Details {
    fn name(&self) -> &'static str {
        "m0003_details"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Details {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let details = Table::alter()
            .table(Alias::new(ENTRIES))
            .add_column(array_null(Alias::new("details"), ColumnType::Text))
            .to_owned();
        manager.alter_table(details).await
    }
}

/// A rule every row keeps, named after the table and the rule.
fn check(table: &str, name: &str, rule: &str) -> Check {
    Check::named(
        Alias::new(format!("{table}_{name}")),
        Expr::cust(rule.to_owned()),
    )
}

async fn index(
    manager: &SchemaManager<'_>,
    table: &str,
    name: &str,
    columns: &[&str],
    unique: bool,
) -> Result<(), DbErr> {
    let mut statement: IndexCreateStatement = Index::create()
        .name(format!("{table}_{name}"))
        .table(Alias::new(table))
        .to_owned();
    for column in columns {
        statement.col(Alias::new(*column));
    }
    if unique {
        statement.unique();
    }
    manager.create_index(statement).await
}

/// Makes a table of workspaces with its id first and its two times last.
async fn make(
    manager: &SchemaManager<'_>,
    mut statement: TableCreateStatement,
) -> Result<(), DbErr> {
    statement
        .col(timestamp_with_time_zone(Alias::new("created_at")))
        .col(timestamp_with_time_zone(Alias::new("updated_at")));
    create_workspace_table(manager, statement).await
}

fn rules() -> TableCreateStatement {
    Table::create()
        .table(Alias::new(RULES))
        .col(pk_uuid(Alias::new("id")))
        .col(uuid(Alias::new("project_id")))
        .col(text(Alias::new("kind")))
        .col(text(Alias::new("channel")))
        .col(boolean(Alias::new("enabled")))
        .check(check(RULES, "kind", &format!("kind {NAME}")))
        .check(check(RULES, "channel", &format!("channel {NAME}")))
        .to_owned()
}

fn entries() -> TableCreateStatement {
    let mut of_rule = ForeignKey::create()
        .name(format!("{ENTRIES}_rule_id_reference"))
        .from(Alias::new(ENTRIES), Alias::new("rule_id"))
        .to(Alias::new(RULES), Alias::new("id"))
        .on_delete(ForeignKeyAction::Restrict)
        .to_owned();
    let position = |column: &str| format!("{column} IS NULL OR {column} >= 1");
    let both = "(previous_position IS NULL) = (current_position IS NULL) \
                AND (previous_position IS NULL) = (earlier_run_id IS NULL)";
    Table::create()
        .table(Alias::new(ENTRIES))
        .col(pk_uuid(Alias::new("id")))
        .col(uuid(Alias::new("project_id")))
        .col(uuid(Alias::new("rule_id")))
        .col(uuid(Alias::new("event_id")))
        .col(uuid_null(Alias::new("run_id")))
        .col(uuid_null(Alias::new("earlier_run_id")))
        .col(text(Alias::new("kind")))
        .col(text(Alias::new("channel")))
        .col(integer_null(Alias::new("previous_position")))
        .col(integer_null(Alias::new("current_position")))
        .col(timestamp_with_time_zone(Alias::new("observed_at")))
        .col(timestamp_with_time_zone_null(Alias::new("read_at")))
        .col(text(Alias::new("delivery")))
        .col(integer(Alias::new("attempts")))
        .col(timestamp_with_time_zone_null(Alias::new("delivered_at")))
        .foreign_key(&mut of_rule)
        .check(check(ENTRIES, "kind", &format!("kind {NAME}")))
        .check(check(ENTRIES, "channel", &format!("channel {NAME}")))
        .check(check(ENTRIES, "delivery", DELIVERY))
        .check(check(ENTRIES, "attempts", "attempts BETWEEN 0 AND 3"))
        .check(check(
            ENTRIES,
            "previous_position",
            &position("previous_position"),
        ))
        .check(check(
            ENTRIES,
            "current_position",
            &position("current_position"),
        ))
        .check(check(ENTRIES, "positions", both))
        .check(check(
            ENTRIES,
            "delivered_at",
            "(delivery IN ('delivered', 'partly-delivered')) = (delivered_at IS NOT NULL)",
        ))
        .to_owned()
}

fn enabled() -> TableCreateStatement {
    let mut of_workspace = reference_to_workspace(ENABLED);
    let mut of_rule = ForeignKey::create()
        .name(format!("{ENABLED}_rule"))
        .from(Alias::new(ENABLED), Alias::new("id"))
        .to(Alias::new(RULES), Alias::new("id"))
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned();
    Table::create()
        .table(Alias::new(ENABLED))
        .col(pk_uuid(Alias::new("id")))
        .col(text(Alias::new("kind")))
        .col(uuid(Alias::new("project_id")))
        .col(ColumnDef::new(Alias::new("workspace_id")).uuid().not_null())
        .col(timestamp_with_time_zone(Alias::new("created_at")))
        .foreign_key(&mut of_workspace)
        .foreign_key(&mut of_rule)
        .to_owned()
}
