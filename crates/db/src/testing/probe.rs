// SPDX-License-Identifier: Apache-2.0
//! The proof that two workspaces never see each other.
//!
//! A test of a module fills every table for both workspaces and then hands in what its code reads and writes. The probe
//! runs that for one workspace, with the rows of the other one there and with them gone, and as both roles of the
//! database. The answers must not differ, and no row of the other workspace may change. It knows nothing about the
//! tables, so nothing has to be adapted when a column is added.
//!
//! Before it believes any of this it makes the mistake itself: a query without the filter, which must show the rows of
//! both workspaces to the owner. A probe that does not see that mistake would see no other one.

use std::fmt::Debug;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_test_utils::two_workspaces;
use sea_orm::{ConnectionTrait, DatabaseBackend, DbErr, FromQueryResult, RuntimeErr, Statement};
use sqlx::error::DatabaseError;
use uuid::Uuid;

use super::{ROLES, Role, TestDatabase};
use crate::connection::{Db, TenantTxn, Txn};
use crate::migration::{MigrationSet, TableGuard};

/// What Postgres answers when a role may not do something.
const NOT_ALLOWED: &str = "42501";

/// What the probe found.
#[derive(Debug, thiserror::Error)]
pub enum Leak {
    /// The test left a table empty, so nothing would be proven about it.
    #[error("the test puts no row of {workspace} into {table}")]
    EmptyTable {
        /// The table.
        table: String,
        /// The name of the workspace.
        workspace: String,
    },
    /// The probe made the mistake on purpose and did not notice it.
    #[error("a query without a filter does not show both workspaces to the owner of {0}")]
    BlindProbe(String),
    /// The row policy of a table lets other rows through.
    #[error("the row policy of {table} {problem}")]
    Policy {
        /// The table.
        table: String,
        /// What it lets through.
        problem: &'static str,
    },
    /// What one workspace reads depends on the rows of the other one.
    #[error(
        "{what} shows other rows as {role:?}: {alone} without the other workspace, {beside} with it"
    )]
    Read {
        /// What was read.
        what: String,
        /// As whom.
        role: Role,
        /// The answer without the other workspace.
        alone: String,
        /// The answer with it.
        beside: String,
    },
    /// What one workspace writes changes rows of the other one.
    #[error("{what} changes rows of the other workspace in {table} as {role:?}")]
    Write {
        /// What was done.
        what: String,
        /// As whom.
        role: Role,
        /// Where rows changed.
        table: String,
    },
    /// The code under test or the database failed.
    #[error(transparent)]
    Failed(#[from] DbErr),
}

/// Runs the code of a module as two workspaces that know nothing of each other.
#[derive(Debug)]
pub struct Probe<'a> {
    database: &'a TestDatabase,
    tables: Vec<String>,
    scope: TenantScope,
    other: WorkspaceId,
}

#[derive(FromQueryResult)]
struct Count {
    count: i64,
}

#[derive(FromQueryResult)]
struct Row {
    row: String,
}

impl<'a> Probe<'a> {
    /// Fills the tables for both workspaces and checks the row policy of each. `fill` runs once per workspace and puts at
    /// least one row into every table with data of workspaces.
    pub async fn start(
        database: &'a TestDatabase,
        fill: impl AsyncFn(&TenantTxn) -> Result<(), DbErr>,
    ) -> Result<Self, Leak> {
        let sets = database.migrator().sets().iter();
        let tables = sets.flat_map(MigrationSet::tables);
        let tables = tables.filter(|table| table.guard == TableGuard::Workspace);
        let [acme, birch] = two_workspaces();
        let probe = Self {
            database,
            tables: tables.map(|table| table.name.to_string()).collect(),
            scope: TenantScope::for_workspace(acme.id),
            other: birch.id,
        };
        let owner = database.app_as(Role::Owner).await;
        for workspace in [&acme, &birch] {
            let txn = owner
                .tenant_txn(&TenantScope::for_workspace(workspace.id))
                .await?;
            fill(&txn).await?;
            txn.commit().await?;
        }
        for table in &probe.tables {
            for workspace in [&acme, &birch] {
                let txn = owner.plain_txn().await?;
                if rows_of(&txn, table, workspace.id).await?.is_empty() {
                    return Err(Leak::EmptyTable {
                        table: table.clone(),
                        workspace: workspace.name.to_string(),
                    });
                }
            }
            probe.check_sight(&owner, table).await?;
            probe.check_policy(table).await?;
        }
        Ok(probe)
    }

    /// The mistake: no filter.
    async fn check_sight(&self, owner: &Db, table: &str) -> Result<(), Leak> {
        let txn = owner.tenant_txn(&self.scope).await?;
        let own = rows_of(&txn, table, self.scope.workspace()).await?.len();
        let all = count(&txn, table).await?;
        if usize::try_from(all).unwrap_or(0) <= own {
            return Err(Leak::BlindProbe(table.to_owned()));
        }
        Ok(())
    }

    async fn check_policy(&self, table: &str) -> Result<(), Leak> {
        let leak = |problem| {
            Err(Leak::Policy {
                table: table.to_owned(),
                problem,
            })
        };
        let app = self.database.app_as(Role::Runtime).await;
        let txn = app.tenant_txn(&self.scope).await?;
        let own = rows_of(&txn, table, self.scope.workspace()).await?.len();
        if count(&txn, table).await? != i64::try_from(own).unwrap_or(i64::MAX) {
            return leak("shows the rows of another workspace");
        }
        let give_away = format!("UPDATE {table} SET workspace_id = '{}'", self.other);
        let given = txn.conn().execute_raw(statement(&give_away)).await;
        if !given.is_err_and(|error| is_refused_by_policy(&error)) {
            return leak("lets a row be given to another workspace");
        }
        drop(txn);
        // The connection of the pool may have served a workspace before, which must leave no trace.
        let txn = app.plain_txn().await?;
        if count(&txn, table).await? != 0 {
            return leak("shows rows to a transaction that names no workspace");
        }
        Ok(())
    }

    /// The ids of the rows the other workspace has in a table. Code that takes the id of a record must treat these like
    /// ids that do not exist, so hand them in as well.
    pub async fn ids_of_the_other(&self, table: &TableName) -> Result<Vec<Uuid>, Leak> {
        let owner = self.database.app_as(Role::Owner).await;
        let txn = owner.plain_txn().await?;
        let question = format!(
            "SELECT id FROM {table} WHERE workspace_id = '{}' ORDER BY id",
            self.other
        );
        let rows = txn.conn().query_all_raw(statement(&question)).await?;
        let ids: Result<_, DbErr> = rows.iter().map(|row| row.try_get("", "id")).collect();
        Ok(ids?)
    }

    /// Proves a read. `read` answers with whatever the code under test answers with.
    pub async fn read<T: Debug>(
        &self,
        what: &str,
        read: impl AsyncFn(&TenantTxn) -> Result<T, DbErr>,
    ) -> Result<(), Leak> {
        for role in ROLES {
            let app = self.database.app_as(role).await;
            let beside = format!("{:?}", read(&app.tenant_txn(&self.scope).await?).await?);
            let alone = self.without_the_other(&read).await?;
            if alone != beside {
                return Err(Leak::Read {
                    what: what.to_owned(),
                    role,
                    alone,
                    beside,
                });
            }
        }
        Ok(())
    }

    /// Reads in a transaction in which the other workspace has no rows, and undoes it.
    async fn without_the_other<T: Debug>(
        &self,
        read: &impl AsyncFn(&TenantTxn) -> Result<T, DbErr>,
    ) -> Result<String, Leak> {
        let owner = self.database.app_as(Role::Owner).await;
        let txn = owner.tenant_txn(&self.scope).await?;
        self.remove_rows_of(&txn, self.other).await?;
        Ok(format!("{:?}", read(&txn).await?))
    }

    /// One table may point at another, and their order is not known here. So this goes round until every table gave up its
    /// rows.
    async fn remove_rows_of(&self, txn: &Txn, workspace: WorkspaceId) -> Result<(), Leak> {
        let mut left = self.tables.clone();
        while !left.is_empty() {
            let mut held = Vec::new();
            let mut last = None;
            for table in &left {
                let nested = txn.nested().await?;
                let remove = format!("DELETE FROM {table} WHERE workspace_id = '{workspace}'");
                match nested.conn().execute_raw(statement(&remove)).await {
                    Ok(_) => nested.commit().await?,
                    Err(error) => {
                        nested.rollback().await?;
                        held.push(table.clone());
                        last = Some(error);
                    }
                }
            }
            if let Some(error) = last.filter(|_| held.len() == left.len()) {
                return Err(error.into());
            }
            left = held;
        }
        Ok(())
    }

    /// Proves a write: no row of the other workspace may change. What it did is undone.
    pub async fn write<T>(
        &self,
        what: &str,
        write: impl AsyncFn(&TenantTxn) -> Result<T, DbErr>,
    ) -> Result<(), Leak> {
        for role in ROLES {
            let app = self.database.app_as(role).await;
            let txn = app.tenant_txn(&self.scope).await?;
            write(&txn).await?;
            let changed = self.changed_table(txn).await?;
            if let Some(table) = changed {
                return Err(Leak::Write {
                    what: what.to_owned(),
                    role,
                    table,
                });
            }
        }
        Ok(())
    }

    async fn changed_table(&self, txn: TenantTxn) -> Result<Option<String>, Leak> {
        let mut after = Vec::new();
        self.look_as_the_other(&txn).await?;
        for table in &self.tables {
            after.push(rows_of(&txn, table, self.other).await?);
        }
        txn.rollback().await?;
        let owner = self.database.app_as(Role::Owner).await;
        let txn = owner.plain_txn().await?;
        for (table, after) in self.tables.iter().zip(after) {
            if rows_of(&txn, table, self.other).await? != after {
                return Ok(Some(table.clone()));
            }
        }
        Ok(None)
    }

    async fn look_as_the_other(&self, txn: &Txn) -> Result<(), DbErr> {
        crate::connection::name_workspace(txn.conn(), self.other).await
    }
}

/// The database checks the policy first. An error about anything else, such as a name that is taken, means that the
/// policy let the row through.
fn is_refused_by_policy(error: &DbErr) -> bool {
    let (DbErr::Exec(RuntimeErr::SqlxError(error)) | DbErr::Query(RuntimeErr::SqlxError(error))) =
        error
    else {
        return false;
    };
    let code = error.as_database_error().and_then(DatabaseError::code);
    code.as_deref() == Some(NOT_ALLOWED)
}

fn statement(text: &str) -> Statement {
    Statement::from_string(DatabaseBackend::Postgres, text)
}

async fn count(txn: &Txn, table: &str) -> Result<i64, DbErr> {
    let question = statement(&format!("SELECT count(*) AS count FROM {table}"));
    let counted = Count::find_by_statement(question).one(txn.conn()).await?;
    Ok(counted.map_or(0, |counted| counted.count))
}

/// Every row of a workspace as text, in a fixed order.
async fn rows_of(txn: &Txn, table: &str, workspace: WorkspaceId) -> Result<Vec<String>, DbErr> {
    let question = format!(
        "SELECT t::text AS row FROM {table} t WHERE workspace_id = '{workspace}' ORDER BY 1"
    );
    let rows = Row::find_by_statement(statement(&question))
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(|row| row.row).collect())
}
