// SPDX-License-Identifier: Apache-2.0
//! For tests of every crate that has tables, behind the feature `testing`: a migrated database for each test, and the
//! probe that proves that two workspaces never see each other.
//!
//! ```ignore
//! let database = TestDatabase::migrated([MyModule.migrations().expect("a set")]).await;
//! let [acme, _] = two_workspaces();
//! let txn = database.app().await.tenant_txn(&TenantScope::for_workspace(acme.id)).await?;
//! ```
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

mod named;
mod probe;
mod rules;
mod sent;

use std::time::Duration;

use async_trait::async_trait;
use ever_pinler_core::clock::{Clock, FixedClock};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_test_utils::{
    Addresses, TEST_NOW, ThrowawayDatabase, Transactions, two_workspaces,
};

use crate::connection::{Connections, Db, OwnerDb, TenantTxn};
use crate::migration::MigrationSet;
use crate::migrator::Migrator;
use crate::settings::{DatabaseSettings, PoolSettings};
use crate::workspaces;

pub use named::NamedWorkspaces;
pub use probe::{Leak, Probe};
pub use rules::{broken_rule, changes_let_through, remove_workspace};
pub use sent::Sent;

/// For the suites of contracts, which hand their transactions to the service of a module.
#[async_trait]
impl Transactions for Db {
    type Transaction = TenantTxn;

    async fn begin(&self, workspace: WorkspaceId) -> TenantTxn {
        let scope = TenantScope::for_workspace(workspace);
        self.tenant_txn(&scope).await.expect("a transaction")
    }

    async fn keep(&self, transaction: TenantTxn) {
        transaction.commit().await.expect("what was done is kept");
    }

    async fn undo(&self, transaction: TenantTxn) {
        transaction
            .rollback()
            .await
            .expect("what was done is undone");
    }
}

/// Who a test works as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The role that owns the tables. Row policies do not bind it, so only the filters in the code hold.
    Owner,
    /// A role that owns nothing, which the policies bind.
    Runtime,
}

/// Both. What a module does must be right as either of them.
pub const ROLES: [Role; 2] = [Role::Owner, Role::Runtime];

/// A database for one test, with the tables of some sets and the [`two_workspaces`] in the list of workspaces. It is gone
/// when this is dropped.
#[derive(Debug)]
pub struct TestDatabase {
    database: ThrowawayDatabase,
    migrator: Migrator,
}

impl TestDatabase {
    /// With the tables of these sets. Every test of a program with the same sets gets a copy of the same form, so the
    /// migrations run once.
    ///
    /// It fails when the tables differ from what the sets declare: a table without its policy, for example.
    pub async fn migrated(sets: impl IntoIterator<Item = MigrationSet>) -> Self {
        let migrator = Migrator::new(sets);
        let key = format!("{:?}", names_of(&migrator));
        let database = ThrowawayDatabase::filled(&key, async |addresses| {
            fill(&migrator, &settings_of(addresses)).await;
        })
        .await;
        Self { database, migrator }
    }

    /// With nothing in it, for tests of the migrator.
    pub async fn empty(migrator: Migrator) -> Self {
        Self {
            database: ThrowawayDatabase::empty().await,
            migrator,
        }
    }

    /// The migrator its tables come from.
    #[must_use]
    pub const fn migrator(&self) -> &Migrator {
        &self.migrator
    }

    /// The settings of a server on this database that has both roles.
    #[must_use]
    pub fn settings(&self) -> DatabaseSettings {
        settings_of(self.database.addresses())
    }

    /// How to reach it, for what a test does behind the back of the code.
    #[must_use]
    pub const fn addresses(&self) -> &Addresses {
        self.database.addresses()
    }

    /// The connections of a server as it runs where the operator gave it two roles. Asked twice, these are two servers.
    pub async fn connections(&self) -> Connections {
        Connections::open(&self.settings())
            .await
            .expect("the database of the test answers")
    }

    /// The connections a module works with, as the role that owns nothing.
    pub async fn app(&self) -> Db {
        self.connections().await.app
    }

    /// The connections a module works with, and how many statements were sent over them.
    pub async fn app_counted(&self) -> (Db, Sent) {
        let sent = Sent::default();
        let app = self.app().await.noting(&sent);
        (app, sent)
    }

    /// The connections a module works with, as one of the two roles.
    pub async fn app_as(&self, role: Role) -> Db {
        let connections = self.connections().await;
        match role {
            Role::Owner => Db::new(connections.owner.pool().clone()),
            Role::Runtime => connections.app,
        }
    }

    /// The connections of the host, as the role that owns the tables.
    pub async fn owner(&self) -> OwnerDb {
        self.connections().await.owner
    }
}

fn names_of(migrator: &Migrator) -> Vec<(String, Vec<String>)> {
    let sets = migrator.sets().iter();
    sets.map(|set| {
        let migrations = set.migrations();
        let names = migrations.iter().map(|one| one.name().to_owned());
        (set.record_table().to_owned(), names.collect())
    })
    .collect()
}

fn settings_of(addresses: &Addresses) -> DatabaseSettings {
    DatabaseSettings {
        owner: Secret::new(&addresses.owner),
        runtime: Some(Secret::new(&addresses.runtime)),
        pool: PoolSettings {
            wait: Duration::from_secs(30),
            ..PoolSettings::of(4)
        },
    }
}

async fn fill(migrator: &Migrator, settings: &DatabaseSettings) {
    let clock = FixedClock::at(TEST_NOW);
    migrator.up(settings, &clock).await.expect("the tables");
    let connections = Connections::open(settings).await.expect("connections");
    let problems = migrator.table_problems(&connections.app).await;
    let problems = problems.expect("the tables are readable");
    assert!(problems.is_empty(), "the tables are wrong: {problems:#?}");
    let txn = connections.owner.txn().await.expect("a transaction");
    for workspace in two_workspaces() {
        let added = workspaces::add(&txn, &workspace, clock.now()).await;
        assert!(added.expect("a workspace"), "it is there already");
    }
    txn.commit().await.expect("two workspaces");
    connections.close().await.expect("no open connection");
}
