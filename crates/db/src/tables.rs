// SPDX-License-Identifier: Apache-2.0
//! Making the tables that hold data of workspaces, and checking that every table is what its owner says.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::sea_query::{
    Alias, ColumnDef, ForeignKey, ForeignKeyCreateStatement, TableCreateStatement, TableName,
    TableRef,
};
use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, QueryResult, Statement,
};
use sea_orm_migration::SchemaManager;

use crate::migration::{MigrationSet, TableGuard};
use crate::{drift, statements, workspaces};

/// The column every row of a workspace's data carries.
pub const WORKSPACE_COLUMN: &str = "workspace_id";

/// Makes a table that holds data of workspaces. The statement says everything but the workspace: this adds the column
/// `workspace_id` with its reference to the list of workspaces, and the row policy. An index that starts with the column
/// belongs to the migration as well, because only the module knows what it sorts by.
pub async fn create_workspace_table(
    manager: &SchemaManager<'_>,
    mut table: TableCreateStatement,
) -> Result<(), DbErr> {
    let name = name_of(&table)?;
    let mut reference = reference_to_workspace(&name);
    table
        .col(
            ColumnDef::new(Alias::new(WORKSPACE_COLUMN))
                .uuid()
                .not_null(),
        )
        .foreign_key(&mut reference);
    manager.create_table(table).await?;
    let policy = statements::workspace_policy(&name);
    manager.get_connection().execute_unprepared(&policy).await?;
    Ok(())
}

/// The reference of the column `workspace_id` to the list of workspaces. A table without a row policy that has the column
/// adds it itself.
#[must_use]
pub fn reference_to_workspace(table: &str) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(format!("{table}_workspace"))
        .from(Alias::new(table), Alias::new(WORKSPACE_COLUMN))
        .to(workspaces::Entity, workspaces::Column::Id)
        .to_owned()
}

fn name_of(table: &TableCreateStatement) -> Result<String, DbErr> {
    match table.get_table_name() {
        Some(TableRef::Table(TableName(None, name), None)) => Ok(name.to_string()),
        _ => Err(DbErr::Migration(
            "a table of a module has a plain name without a schema".to_owned(),
        )),
    }
}

/// What has to hold for a table with data of workspaces: the question about it, the right answer, and what is wrong
/// with a table that gives the other one.
const WORKSPACE_RULES: [(&str, bool, &str); 4] = [
    (
        "has_workspace",
        true,
        "has no column workspace_id that is never empty",
    ),
    (
        "has_index",
        true,
        "has no index that starts with workspace_id",
    ),
    (
        "has_policy",
        true,
        "has no row policy that binds every command",
    ),
    (
        "is_forced",
        false,
        "forces its row policy on the owner, which empties the nightly dump",
    ),
];

/// Every difference between the tables of a migrated database and what their owners declared.
pub(crate) async fn table_problems(
    database: &DatabaseConnection,
    sets: &[&MigrationSet],
) -> Result<Vec<String>, DbErr> {
    let mut declared = BTreeMap::new();
    for set in sets {
        for table in set.tables() {
            declared.insert(table.name.as_str().to_owned(), (&table.guard, set.prefix()));
        }
    }
    let mut found = BTreeSet::new();
    let mut problems = Vec::new();
    for table in rows(database, statements::TABLES).await? {
        let name: String = table.try_get("", "name")?;
        match declared.get(&name) {
            Some((TableGuard::Workspace, _)) => problems.extend(workspace_problems(&table, &name)?),
            Some((TableGuard::Listed { .. }, _)) if table.try_get("", "is_guarded")? => {
                problems.push(format!(
                    "{name} is listed as a table without a policy and has one"
                ));
            }
            Some(_) => {}
            None if sets.iter().any(|set| set.record_table() == name) => {}
            None => problems.push(format!("nobody declares the table {name}")),
        }
        found.insert(name);
    }
    let columns = drift::read(&rows(database, statements::COLUMNS).await?)?;
    for table in sets.iter().flat_map(|set| set.tables()) {
        let name = table.name.as_str();
        if let (Some(entity), Some(columns)) = (table.columns(), columns.get(name)) {
            problems.extend(drift::differences(name, entity, columns));
        }
    }
    let missing = declared.keys().filter(|name| !found.contains(*name));
    problems.extend(missing.map(|name| format!("no migration makes the declared table {name}")));
    for reference in rows(database, statements::REFERENCES).await? {
        let from: String = reference.try_get("", "from_table")?;
        let to: String = reference.try_get("", "to_table")?;
        let owner = |name: &str| declared.get(name).map(|(_, prefix)| *prefix);
        if to != workspaces::TABLE && owner(&from) != owner(&to) {
            problems.push(format!(
                "{from} has a reference to {to}, a table of another owner"
            ));
        }
    }
    for row in rows(database, statements::MACHINERY).await? {
        let name: String = row.try_get("", "name")?;
        problems.push(format!("{name}: the code does such work, not the database"));
    }
    Ok(problems)
}

fn workspace_problems(table: &QueryResult, name: &str) -> Result<Vec<String>, DbErr> {
    let mut problems = Vec::new();
    for (question, right, problem) in WORKSPACE_RULES {
        let answer: bool = table.try_get("", question)?;
        if answer != right {
            problems.push(format!("{name} {problem}"));
        }
    }
    Ok(problems)
}

async fn rows(database: &DatabaseConnection, question: &str) -> Result<Vec<QueryResult>, DbErr> {
    let question = Statement::from_string(DatabaseBackend::Postgres, question);
    database.query_all_raw(question).await
}
