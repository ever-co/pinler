// SPDX-License-Identifier: Apache-2.0
//! Brings a database to the state this build needs. It only goes forward.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use ever_pinler_core::clock::Clock;
use ever_pinler_core::secret::Secret;
use sea_orm::sea_query::{Alias, ColumnDef, Expr, Func, InsertStatement, Order, Query, Table};
use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, Statement, TransactionTrait,
};
use sea_orm_migration::{MigrationTrait, SchemaManager};
use sqlx::{AssertSqlSafe, Connection, Executor, PgConnection};
use time::OffsetDateTime;

use crate::connection::{Db, Txn, open};
use crate::migration::{HOST_PREFIX, MigrationSet, RECORD};
use crate::settings::{DatabaseSettings, PoolSettings};
use crate::{statements, tables, workspaces};

/// The number every migrator of Pinler asks the database to lock.
const LOCK_KEY: i64 = 0x5049_4E4C_4552;

/// How long a migrator waits for another one.
const LOCK_WAIT: Duration = Duration::from_mins(10);

/// How long a migration waits for a table others are using. While it waits, they wait behind it.
const TABLE_WAIT: &str = "30s";

/// Why a database was not migrated.
#[derive(Debug, thiserror::Error)]
pub enum MigrateError {
    /// The sets of this build contradict each other. Nothing was changed.
    #[error("the migrations of this build do not fit together: {}", .0.join("; "))]
    Problems(Vec<String>),
    /// Another migrator did not come to an end.
    #[error("another migration of this database is still running")]
    Busy,
    /// The connection that held the lock broke, so another migrator may have started.
    #[error("the lock of the migration was lost: {0}")]
    LockLost(sqlx::Error),
    /// The role the server is to work as does not exist.
    #[error("the database has no role {0}, which PINLER_RUNTIME_DATABASE_URL names")]
    NoRole(String),
    /// Row policies do not bind the role the server is to work as, so it protects nothing.
    #[error(
        "the role {0} sees the rows of every workspace: it owns the tables or may bypass their policies"
    )]
    UnboundRole(String),
    /// A migration failed. Those before it are applied, and the next run starts with this one.
    #[error("the migration {migration} of {owner} failed: {error}")]
    Failed {
        /// Whose it is.
        owner: String,
        /// Its name.
        migration: String,
        /// What the database said.
        error: DbErr,
    },
    /// The database refused something else.
    #[error(transparent)]
    Database(#[from] DbErr),
    /// The connection that holds the lock could not be used.
    #[error(transparent)]
    Connection(#[from] sqlx::Error),
}

/// Where one set stands in a database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetStatus {
    /// Whose set it is.
    pub owner: String,
    /// What was applied, in the order of the set.
    pub applied: Vec<String>,
    /// What this build still has to apply.
    pub pending: Vec<String>,
    /// What a newer build applied. Migrations only add, so this build works with them.
    pub newer: Vec<String>,
}

/// A migration that was applied just now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// Whose it is.
    pub owner: String,
    /// Its name.
    pub migration: String,
}

/// The migration sets of a build in their order.
#[derive(Debug, Clone)]
pub struct Migrator {
    sets: Vec<MigrationSet>,
    lock_wait: Duration,
}

impl Migrator {
    /// With the sets of the host in any place and the sets of the modules in the order in which they need each other. The
    /// list of workspaces comes first, then the host, then the modules.
    #[must_use]
    pub fn new(sets: impl IntoIterator<Item = MigrationSet>) -> Self {
        let mut all = vec![workspaces::migration_set()];
        all.extend(sets);
        all.sort_by_key(|set| !set.is_of_host());
        Self {
            sets: all,
            lock_wait: LOCK_WAIT,
        }
    }

    /// Waits only so long for another migrator.
    #[must_use]
    pub const fn lock_wait(mut self, wait: Duration) -> Self {
        self.lock_wait = wait;
        self
    }

    /// The sets in the order in which they run.
    #[must_use]
    pub fn sets(&self) -> &[MigrationSet] {
        &self.sets
    }

    /// What contradicts itself in one set or between two. No database is needed.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems: Vec<String> = self.sets.iter().flat_map(MigrationSet::problems).collect();
        let mut names = BTreeSet::new();
        for set in &self.sets {
            let tables = set.tables().iter().map(|table| table.name.as_str());
            for name in tables.chain([set.record_table()]) {
                if !names.insert(name) {
                    problems.push(format!("two owners make the table {name}"));
                }
            }
        }
        problems
    }

    /// Applies what is pending, each migration in a transaction of its own. Run by two servers at the same time, one waits
    /// for the other and then finds nothing to do.
    ///
    /// The role the server works as gets its rights here, for the tables that are there and for those still to come.
    pub async fn up(
        &self,
        settings: &DatabaseSettings,
        clock: &dyn Clock,
    ) -> Result<Vec<Applied>, MigrateError> {
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(MigrateError::Problems(problems));
        }
        let mut lock = Lock::take(&settings.owner, self.lock_wait).await?;
        let runtime = settings.runtime_role();
        let fewer_rights = self.sets.iter().flat_map(never_change).collect();
        lock.prepare(runtime.as_deref(), &fewer_rights).await?;
        let database = open(&settings.owner, &PoolSettings::of(1), false).await?;
        let mut applied = Vec::new();
        for set in self.in_use(&database).await? {
            self.make_record_table(&database, set).await?;
            if let Some(role) = &runtime {
                lock.run(statements::read_only(set.record_table(), role))
                    .await?;
            }
            applied.extend(apply(&mut lock, &database, set, clock).await?);
            if let Some(role) = &runtime {
                for (table, rights) in never_change(set) {
                    lock.run(statements::without(rights, table, role)).await?;
                }
            }
        }
        database.close().await?;
        lock.release().await?;
        Ok(applied)
    }

    /// Where every set stands. It changes nothing and works as any role of the server.
    pub async fn status(&self, db: &Db) -> Result<Vec<SetStatus>, DbErr> {
        let database = db.pool();
        let manager = SchemaManager::new(database);
        let mut status = Vec::with_capacity(self.sets.len());
        for set in self.in_use(database).await? {
            let recorded = if manager.has_table(set.record_table()).await? {
                recorded(database, set.record_table()).await?
            } else {
                Vec::new()
            };
            status.push(status_of(set, &recorded));
        }
        Ok(status)
    }

    /// Every difference between the tables of a migrated database and what their owners declare: a table without its
    /// policy, a table nobody declares, a reference from one owner to another.
    pub async fn table_problems(&self, db: &Db) -> Result<Vec<String>, DbErr> {
        let sets = self.in_use(db.pool()).await?;
        tables::table_problems(db.pool(), &sets).await
    }

    /// The sets with tables in this database, now or after the next run: all but those of modules the operator left out
    /// from the start.
    async fn in_use(&self, database: &DatabaseConnection) -> Result<Vec<&MigrationSet>, DbErr> {
        let manager = SchemaManager::new(database);
        let mut sets = Vec::with_capacity(self.sets.len());
        for set in &self.sets {
            if !set.is_left_out() || manager.has_table(set.record_table()).await? {
                sets.push(set);
            }
        }
        Ok(sets)
    }

    async fn make_record_table(
        &self,
        database: &DatabaseConnection,
        set: &MigrationSet,
    ) -> Result<(), DbErr> {
        let record = Table::create()
            .table(Alias::new(set.record_table()))
            .if_not_exists()
            .col(ColumnDef::new("name").text().not_null().primary_key())
            .col(
                ColumnDef::new("applied_at")
                    .timestamp_with_time_zone()
                    .not_null(),
            )
            .to_owned();
        database.execute(&record).await.map(drop)
    }
}

/// Who has tables in a database, as their records of migrations say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableOwners(BTreeSet<String>);

impl TableOwners {
    /// Asks the database.
    pub async fn read(txn: &Txn) -> Result<Self, DbErr> {
        let records = Statement::from_string(DatabaseBackend::Postgres, statements::RECORDS);
        let rows = txn.conn().query_all_raw(records).await?;
        let names = rows.iter().map(|row| row.try_get("", "name"));
        Ok(Self(names.collect::<Result<_, _>>()?))
    }

    /// Whether the owner of a set has its tables here.
    #[must_use]
    pub fn have(&self, set: &MigrationSet) -> bool {
        self.0.contains(set.record_table())
    }

    /// The owners of none of these sets, by what the names of their tables start with.
    #[must_use]
    pub fn apart_from(&self, known: &[MigrationSet]) -> Vec<String> {
        let is_known = |name: &str| known.iter().any(|set| set.record_table() == name);
        let others = self.0.iter().filter(|name| !is_known(name));
        others
            .map(|name| name.trim_end_matches(RECORD).to_owned())
            .collect()
    }

    /// The modules among them. Which parts the host has is left aside, so whoever knows only the modules can ask.
    #[must_use]
    pub fn modules_apart_from(&self, known: &[MigrationSet]) -> Vec<String> {
        let mut others = self.apart_from(known);
        others.retain(|name| !name.starts_with(HOST_PREFIX));
        others
    }
}

/// The connection that holds the lock, beside the one that works. It is never replaced by a new one, so when it breaks
/// the lock is known to be lost.
struct Lock(PgConnection);

impl Lock {
    async fn take(address: &Secret, wait: Duration) -> Result<Self, MigrateError> {
        let mut connection = PgConnection::connect(address.reveal()).await?;
        let taking = sqlx::query(statements::LOCK)
            .bind(LOCK_KEY)
            .execute(&mut connection);
        match tokio::time::timeout(wait, taking).await {
            Ok(taken) => taken?,
            Err(_) => return Err(MigrateError::Busy),
        };
        Ok(Self(connection))
    }

    async fn run(&mut self, statement: String) -> Result<(), sqlx::Error> {
        self.0.execute(AssertSqlSafe(statement)).await.map(drop)
    }

    /// Makes the schema, and gives the role of the server its rights in it: fewer on the tables whose rows
    /// never change.
    async fn prepare(
        &mut self,
        runtime: Option<&str>,
        never_change: &BTreeMap<&str, &[&str]>,
    ) -> Result<(), MigrateError> {
        let exists: bool = sqlx::query_scalar(statements::SCHEMA_EXISTS)
            .fetch_one(&mut self.0)
            .await?;
        if !exists {
            self.0.execute(statements::CREATE_SCHEMA).await?;
        }
        let Some(role) = runtime else {
            return Ok(());
        };
        let unbound: Option<bool> = sqlx::query_scalar(statements::ROLE)
            .bind(role)
            .fetch_optional(&mut self.0)
            .await?;
        match unbound {
            None => Err(MigrateError::NoRole(role.to_owned())),
            Some(true) => Err(MigrateError::UnboundRole(role.to_owned())),
            Some(false) => {
                let there: Vec<String> = sqlx::query_scalar(statements::THERE)
                    .bind(never_change.keys().copied().collect::<Vec<_>>())
                    .fetch_all(&mut self.0)
                    .await?;
                let mut rights = vec![statements::grants(role)];
                let fewer = never_change
                    .iter()
                    .filter(|(table, _)| there.iter().any(|one| one == *table));
                rights.extend(
                    fewer.map(|(table, refused)| statements::without(refused, table, role)),
                );
                // One text is one transaction, so there is no moment in which such a row could change.
                Ok(self.run(rights.join("; ")).await?)
            }
        }
    }

    async fn still_held(&mut self) -> Result<(), MigrateError> {
        self.0.ping().await.map_err(MigrateError::LockLost)
    }

    /// The lock ends with its connection.
    async fn release(self) -> Result<(), sqlx::Error> {
        self.0.close().await
    }
}

/// The tables of a set whose rows never change, each with the rights the role of the server does not get.
fn never_change(set: &MigrationSet) -> impl Iterator<Item = (&str, &'static [&'static str])> {
    let tables = set.tables().iter();
    let tables = tables.map(|table| (table.name.as_str(), table.refused()));
    tables.filter(|(_, refused)| !refused.is_empty())
}

async fn apply(
    lock: &mut Lock,
    database: &DatabaseConnection,
    set: &MigrationSet,
    clock: &dyn Clock,
) -> Result<Vec<Applied>, MigrateError> {
    let recorded = recorded(database, set.record_table()).await?;
    let mut applied = Vec::new();
    for migration in set.migrations() {
        let name = migration.name().to_owned();
        if recorded.contains(&name) {
            continue;
        }
        lock.still_held().await?;
        let record = record(set.record_table(), &name, clock.now());
        let done = if migration.use_transaction() == Some(false) {
            apply_in_the_open(database, migration.as_ref(), &record).await
        } else {
            apply_in_a_transaction(database, migration.as_ref(), &record).await
        };
        done.map_err(|error| MigrateError::Failed {
            owner: set.owner().to_owned(),
            migration: name.clone(),
            error,
        })?;
        applied.push(Applied {
            owner: set.owner().to_owned(),
            migration: name,
        });
    }
    Ok(applied)
}

/// The migration and its record are kept together or not at all.
async fn apply_in_a_transaction(
    database: &DatabaseConnection,
    migration: &dyn MigrationTrait,
    record: &InsertStatement,
) -> Result<(), DbErr> {
    let txn = database.begin().await?;
    let wait = Query::select()
        .expr(Func::cust("set_config").args([
            Expr::val("lock_timeout"),
            Expr::val(TABLE_WAIT),
            Expr::val(true),
        ]))
        .to_owned();
    txn.query_one(&wait).await?;
    migration.up(&SchemaManager::new(&txn)).await?;
    txn.execute(record).await?;
    txn.commit().await
}

/// For the rare statement that refuses to run in a transaction, such as building an index beside running writes. A crash
/// can leave it done without its record, so such a migration must do no harm when it runs again.
async fn apply_in_the_open(
    database: &DatabaseConnection,
    migration: &dyn MigrationTrait,
    record: &InsertStatement,
) -> Result<(), DbErr> {
    migration.up(&SchemaManager::new(database)).await?;
    database.execute(record).await.map(drop)
}

async fn recorded(database: &DatabaseConnection, table: &str) -> Result<Vec<String>, DbErr> {
    let question = Query::select()
        .column("name")
        .from(Alias::new(table))
        .order_by("name", Order::Asc)
        .to_owned();
    let rows = database.query_all(&question).await?;
    rows.iter().map(|row| row.try_get("", "name")).collect()
}

fn record(table: &str, name: &str, now: OffsetDateTime) -> InsertStatement {
    let mut insert = Query::insert();
    insert
        .into_table(Alias::new(table))
        .columns(["name", "applied_at"])
        .values_panic([Expr::val(name), Expr::val(now)]);
    insert
}

fn status_of(set: &MigrationSet, recorded: &[String]) -> SetStatus {
    let own: Vec<String> = set
        .migrations()
        .iter()
        .map(|migration| migration.name().to_owned())
        .collect();
    let newer = recorded.iter().filter(|name| !own.contains(name));
    let newer = newer.cloned().collect();
    let (applied, pending) = own.into_iter().partition(|name| recorded.contains(name));
    SetStatus {
        owner: set.owner().to_owned(),
        applied,
        pending,
        newer,
    }
}
