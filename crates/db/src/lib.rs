// SPDX-License-Identifier: Apache-2.0
//! Database connections, transactions limited to one workspace, and the migration sets of modules.
//!
//! A module reads and writes inside a transaction it gets from [`Db`]. [`TenantTxn`] tells the database which workspace
//! the work is for, so the row policies hold beside the filter in the code.

mod answer;
mod connection;
mod drift;
mod migration;
mod migrator;
mod plan;
mod settings;
mod statements;
mod tables;
#[cfg(feature = "testing")]
pub mod testing;
pub mod workspaces;

pub use answer::{unanswered, unknown_if_kept};
pub use connection::{Connections, Db, OwnerDb, SCHEMA, TENANT_SETTING, TenantTxn, Txn};
pub use migration::{MigrationSet, NoPolicy, TableDecl, TableGuard};
pub use migrator::{Applied, MigrateError, Migrator, SetStatus, TableOwners};
pub use plan::{HostPlan, erase_rows, move_rows, page_by, page_of};
pub use sea_orm::DbErr;
pub use settings::{DatabaseSettings, PoolSettings};
pub use tables::{WORKSPACE_COLUMN, create_workspace_table, reference_to_workspace};
