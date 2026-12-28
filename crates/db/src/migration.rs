// SPDX-License-Identifier: Apache-2.0
//! The migrations of one owner and the tables they make.

use std::collections::BTreeSet;

use ever_pinler_core::name::{ModuleId, TableName};
use sea_orm::EntityTrait;
use sea_orm_migration::MigrationTrait;

use crate::drift::{EntityColumn, columns_of};
use crate::tables::WORKSPACE_COLUMN;

/// How the name of every record of migrations ends. A data table must not end so, or it is taken for the record of a
/// module that is not in the build.
pub(crate) const RECORD: &str = "_migrations";

/// What the name of every table of the host starts with. No module has this id.
pub(crate) const HOST_PREFIX: &str = "host_";

/// How the rows of a table are kept apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableGuard {
    /// By `workspace_id` and a row policy on it.
    Workspace,
    /// By the code of its one owner alone. Such a table is on a written list with the reason, and holds ids, dates,
    /// states and digests unless it is about persons.
    Listed {
        /// Why it has no policy.
        because: NoPolicy,
        /// The reason in words.
        reason: String,
    },
}

/// Why a table has no row policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoPolicy {
    /// It is about persons, who belong to no workspace.
    Persons,
    /// It is asked before anyone knows the workspace: who holds this key, whose project is this.
    BeforeWorkspace,
    /// It serves the whole installation.
    Installation,
}

/// What happens to a row of a table once it is there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum RowLife {
    /// It changes and goes.
    #[default]
    Free,
    /// It never changes, and it may go.
    Unchanging,
    /// It never changes and stays as long as its workspace.
    Frozen,
}

/// A table a migration set makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDecl {
    /// Its name, which starts with the id of its owner.
    pub name: TableName,
    /// How its rows are kept apart.
    pub guard: TableGuard,
    /// The name and the columns of the entity that asks for it.
    entity: Option<(String, Vec<EntityColumn>)>,
    rows: RowLife,
}

impl TableDecl {
    /// A table with the data of workspaces.
    #[must_use]
    pub const fn workspace(name: TableName) -> Self {
        Self {
            name,
            guard: TableGuard::Workspace,
            entity: None,
            rows: RowLife::Free,
        }
    }

    /// A table without a row policy, and why.
    #[must_use]
    pub fn listed(name: TableName, because: NoPolicy, reason: impl Into<String>) -> Self {
        Self {
            name,
            guard: TableGuard::Listed {
                because,
                reason: reason.into(),
            },
            entity: None,
            rows: RowLife::Free,
        }
    }

    /// A table whose rows never change once they are there: the role of the server may read them and add new ones, and
    /// nothing else. A row goes and moves only with its workspace, which the role that owns the tables does.
    ///
    /// Such a row cannot be locked either, because `FOR UPDATE` and `FOR SHARE` need the right to change it.
    #[must_use]
    pub const fn frozen(mut self) -> Self {
        self.rows = RowLife::Frozen;
        self
    }

    /// A table whose rows never change once they are there, and may go: the role of the server may read them, add new ones and
    /// take some out. Which ones have to stay is for the database too: a reference from a frozen table keeps the row it
    /// leads to.
    #[must_use]
    pub const fn unchanging(mut self) -> Self {
        self.rows = RowLife::Unchanging;
        self
    }

    /// Whether its rows never change and never go. See [`Self::frozen`].
    #[must_use]
    pub const fn is_frozen(&self) -> bool {
        matches!(self.rows, RowLife::Frozen)
    }

    /// The rights on this table that the role of the server does not get.
    pub(crate) const fn refused(&self) -> &'static [&'static str] {
        match self.rows {
            RowLife::Free => &[],
            RowLife::Unchanging => &["UPDATE"],
            RowLife::Frozen => &["UPDATE", "DELETE"],
        }
    }

    /// With the entity that asks for it. The check of the tables then compares both, so a test with a database fails when
    /// one was changed without the other.
    #[must_use]
    pub fn entity<E: EntityTrait>(mut self, entity: E) -> Self {
        self.entity = Some((entity.table_name().to_owned(), columns_of::<E>()));
        self
    }

    /// Whether a row of it belongs to a workspace: it has the row policy, or its entity has the column.
    #[must_use]
    pub fn holds_workspaces(&self) -> bool {
        let mut columns = self.columns().unwrap_or_default().iter();
        let has_column = columns.any(|column| column.name() == WORKSPACE_COLUMN);
        self.guard == TableGuard::Workspace || has_column
    }

    /// The columns its entity knows, each as `table.column`.
    #[must_use]
    pub fn column_names(&self) -> Vec<String> {
        let columns = self.columns().unwrap_or_default().iter();
        let names = columns.map(|column| format!("{}.{}", self.name, column.name()));
        names.collect()
    }

    pub(crate) fn columns(&self) -> Option<&[EntityColumn]> {
        self.entity.as_ref().map(|(_, columns)| columns.as_slice())
    }

    /// An entity that asks for another table than the one it stands at.
    fn problem(&self) -> Option<String> {
        let (asks_for, _) = self.entity.as_ref()?;
        let name = self.name.as_str();
        (asks_for != name).then(|| format!("the entity of table {name} asks for {asks_for}"))
    }
}

/// The migrations of one module, or of one part of the host. Each set keeps its own record of what was applied.
///
/// Only the [`Migrator`](crate::Migrator) runs a set, and only forward. A migration runs in a transaction unless its
/// `use_transaction` answers `Some(false)`. Such a one can stop half way and run again, so it starts by removing what is
/// left of the last try: an index that was being built beside running writes stays behind under its name and is not used.
#[derive(Debug, Clone)]
pub struct MigrationSet {
    owner: String,
    prefix: String,
    record_table: String,
    of_host: bool,
    is_left_out: bool,
    migrations: fn() -> Vec<Box<dyn MigrationTrait>>,
    tables: Vec<TableDecl>,
}

impl MigrationSet {
    /// The set of a module.
    #[must_use]
    pub fn of_module(
        id: &ModuleId,
        migrations: fn() -> Vec<Box<dyn MigrationTrait>>,
        tables: Vec<TableDecl>,
    ) -> Self {
        let prefix = id.table_prefix();
        Self {
            owner: id.to_string(),
            record_table: format!("{prefix}migrations"),
            prefix,
            of_host: false,
            is_left_out: false,
            migrations,
            tables,
        }
    }

    /// The set of one part of the host, for example `jobs`. Its tables start with `host_`, and it runs before the set of
    /// any module.
    #[must_use]
    pub fn of_host(
        part: &'static str,
        migrations: fn() -> Vec<Box<dyn MigrationTrait>>,
        tables: Vec<TableDecl>,
    ) -> Self {
        Self {
            owner: format!("host {part}"),
            prefix: HOST_PREFIX.to_owned(),
            record_table: format!("{HOST_PREFIX}{part}{RECORD}"),
            of_host: true,
            is_left_out: false,
            migrations,
            tables,
        }
    }

    /// The set of a module the operator left out. Nothing is made for it. Tables it has from before are kept up to date, so
    /// that the data in them can be exported and erased.
    #[must_use]
    pub const fn left_out(mut self) -> Self {
        self.is_left_out = true;
        self
    }

    /// Whether its module was left out.
    #[must_use]
    pub const fn is_left_out(&self) -> bool {
        self.is_left_out
    }

    /// Whose set it is, for people.
    #[must_use]
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// Whether it belongs to the host.
    #[must_use]
    pub const fn is_of_host(&self) -> bool {
        self.of_host
    }

    /// Its migrations in their order.
    #[must_use]
    pub fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        (self.migrations)()
    }

    /// What the name of every table of its owner starts with.
    #[must_use]
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// The tables it makes.
    #[must_use]
    pub fn tables(&self) -> &[TableDecl] {
        &self.tables
    }

    /// The name of the table that records what was applied.
    #[must_use]
    pub fn record_table(&self) -> &str {
        &self.record_table
    }

    /// What contradicts itself: a table whose name does not start with the id of its owner, or ends as the record of the
    /// migrations of an owner does, and a migration named twice.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems: Vec<String> = self
            .tables
            .iter()
            .filter(|table| !table.name.as_str().starts_with(&self.prefix))
            .map(|table| format!("table {} does not start with {}", table.name, self.prefix))
            .collect();
        let records = self
            .tables
            .iter()
            .filter(|table| table.name.as_str().ends_with(RECORD));
        let records = records.map(|table| {
            let name = &table.name;
            format!("table {name} ends with {RECORD}, which only the record of the migrations of an owner may")
        });
        problems.extend(records);
        problems.extend(self.tables.iter().filter_map(TableDecl::problem));
        let mut seen = BTreeSet::new();
        for migration in self.migrations() {
            let name = migration.name();
            if !seen.insert(name.to_owned()) {
                problems.push(format!("{} has two migrations named {name}", self.owner));
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_carries_the_name_of_its_owner() {
        let module = ModuleId::from_static("public-tools");
        let tables = vec![
            TableDecl::workspace(TableName::from_static("public_tools_checks")),
            TableDecl::listed(
                TableName::from_static("checks_index"),
                NoPolicy::BeforeWorkspace,
                "A visitor asks for a check before there is a workspace.",
            ),
        ];
        let set = MigrationSet::of_module(&module, Vec::new, tables);
        assert_eq!(set.record_table(), "public_tools_migrations");
        assert_eq!(
            set.problems(),
            ["table checks_index does not start with public_tools_"]
        );
    }

    #[test]
    fn a_table_is_not_named_like_a_record_of_migrations() {
        let module = ModuleId::from_static("sites");
        let tables = vec![
            TableDecl::workspace(TableName::from_static("sites_migrations")),
            TableDecl::workspace(TableName::from_static("sites_pages")),
        ];
        let set = MigrationSet::of_module(&module, Vec::new, tables);
        assert_eq!(
            set.problems(),
            [
                "table sites_migrations ends with _migrations, which only the record of the migrations of an owner may"
            ]
        );
    }
}
