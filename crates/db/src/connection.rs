// SPDX-License-Identifier: Apache-2.0
//! Connections and transactions.

use std::any::Any;
use std::ops::Deref;
use std::time::Duration;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::record::Cause;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_core::transaction::Transaction;
use sea_orm::sea_query::{Expr, Func, Query};
use sea_orm::{
    AccessMode, ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DatabaseTransaction,
    DbErr, IsolationLevel, TransactionTrait,
};

use crate::settings::{DatabaseSettings, PoolSettings};

/// The setting of a transaction that row policies compare `workspace_id` with.
pub const TENANT_SETTING: &str = "pinler.tenant";

/// The schema that holds every table of Pinler.
pub const SCHEMA: &str = "pinler";

/// What the owner of the tables gets beside the connections of a runtime role: one that works, one that looks.
const OWNER_CONNECTIONS: u32 = 2;

/// A connection nobody used for so long is asked whether it still answers before it is used again.
const ASK_AFTER: Duration = Duration::from_secs(5);

/// Opens connections that look for tables in [`SCHEMA`]. The choice is made on every new connection, so also on one that
/// replaces a broken one, and it is the only thing a connection remembers.
pub(crate) async fn open(
    address: &Secret,
    pool: &PoolSettings,
    lazy: bool,
) -> Result<DatabaseConnection, DbErr> {
    let mut options = ConnectOptions::new(address.reveal());
    options
        .max_connections(pool.connections)
        .min_connections(0)
        .acquire_timeout(pool.wait)
        .idle_timeout(pool.idle)
        .max_lifetime(pool.lifetime)
        .test_before_acquire_if_idle_for(ASK_AFTER)
        .set_schema_search_path(SCHEMA)
        .set_application_name("ever-pinler")
        .connect_lazy(lazy)
        .sqlx_logging(false);
    Database::connect(options).await
}

/// The connections of one server.
#[derive(Debug, Clone)]
pub struct Connections {
    /// For requests, jobs and everything else a module does.
    pub app: Db,
    /// For migrations and data plans. Where one role does everything, it shares the connections of `app`.
    pub owner: OwnerDb,
}

impl Connections {
    /// Opens them. It fails when the database does not answer.
    pub async fn open(settings: &DatabaseSettings) -> Result<Self, DbErr> {
        let Some(runtime) = &settings.runtime else {
            let pool = open(&settings.owner, &settings.pool, false).await?;
            return Ok(Self {
                app: Db::new(pool.clone()),
                owner: OwnerDb::new(pool),
            });
        };
        let app = open(runtime, &settings.pool, false).await?;
        let few = PoolSettings {
            connections: OWNER_CONNECTIONS,
            ..settings.pool
        };
        let owner = open(&settings.owner, &few, true).await?;
        Ok(Self {
            app: Db::new(app),
            owner: OwnerDb::new(owner),
        })
    }

    /// Waits until the running transactions end, then closes every connection.
    pub async fn close(self) -> Result<(), DbErr> {
        self.app.pool.close().await?;
        self.owner.pool.close().await
    }
}

/// The connections of the application. A copy shares the same pool.
#[derive(Debug, Clone)]
pub struct Db {
    pool: DatabaseConnection,
}

impl Db {
    /// Over an open pool.
    #[must_use]
    pub const fn new(pool: DatabaseConnection) -> Self {
        Self { pool }
    }

    /// Begins a transaction for the data of one workspace.
    pub async fn tenant_txn(&self, scope: &TenantScope) -> Result<TenantTxn, DbErr> {
        let inner = self.pool.begin().await?;
        name_workspace(&inner, scope.workspace()).await?;
        let txn = Txn {
            inner,
            workspace: Some(scope.workspace()),
            cause: None,
        };
        Ok(TenantTxn { txn, scope: *scope })
    }

    pub(crate) const fn pool(&self) -> &DatabaseConnection {
        &self.pool
    }

    /// Whether the database answers.
    pub async fn ping(&self) -> Result<(), DbErr> {
        self.pool.ping().await
    }

    /// Begins a transaction for tables without a workspace, see [`TableGuard::Listed`](crate::TableGuard::Listed). Row
    /// policies show nothing of any workspace in it.
    pub async fn plain_txn(&self) -> Result<Txn, DbErr> {
        Ok(Txn {
            inner: self.pool.begin().await?,
            workspace: None,
            cause: None,
        })
    }
}

/// Tells the row policies whose rows the transaction is about. The setting ends with the transaction.
pub(crate) async fn name_workspace(
    txn: &DatabaseTransaction,
    workspace: WorkspaceId,
) -> Result<(), DbErr> {
    let name = Query::select()
        .expr(Func::cust("set_config").args([
            Expr::val(TENANT_SETTING),
            Expr::val(workspace.to_string()),
            Expr::val(true),
        ]))
        .to_owned();
    txn.query_one(&name).await.map(drop)
}

/// The connections of the role that owns the tables, which row policies do not bind. Only the host holds them: for
/// migrations and for the data plans of modules.
#[derive(Debug, Clone)]
pub struct OwnerDb {
    pool: DatabaseConnection,
}

impl OwnerDb {
    /// Over an open pool of the owner.
    #[must_use]
    pub const fn new(pool: DatabaseConnection) -> Self {
        Self { pool }
    }

    #[cfg(feature = "testing")]
    pub(crate) const fn pool(&self) -> &DatabaseConnection {
        &self.pool
    }

    /// Begins a transaction that sees every workspace.
    pub async fn txn(&self) -> Result<Txn, DbErr> {
        Ok(Txn {
            inner: self.pool.begin().await?,
            workspace: None,
            cause: None,
        })
    }

    /// Begins a transaction that sees every workspace as it is now, whatever others change meanwhile, and writes nothing.
    pub async fn snapshot(&self) -> Result<Txn, DbErr> {
        let (level, mode) = (IsolationLevel::RepeatableRead, AccessMode::ReadOnly);
        let begun = self.pool.begin_with_config(Some(level), Some(mode)).await?;
        Ok(Txn {
            inner: begun,
            workspace: None,
            cause: None,
        })
    }
}

/// A running transaction. What is not committed is undone when it is dropped.
#[derive(Debug)]
pub struct Txn {
    inner: DatabaseTransaction,
    workspace: Option<WorkspaceId>,
    cause: Option<Cause>,
}

impl Txn {
    /// What a query runs on: `Entity::find().all(txn.conn())`.
    #[must_use]
    pub const fn conn(&self) -> &DatabaseTransaction {
        &self.inner
    }

    /// The workspace it is limited to.
    #[must_use]
    pub const fn workspace(&self) -> Option<WorkspaceId> {
        self.workspace
    }

    /// Says what caused the change, for every event that is sent in it. A person who acts causes none.
    #[must_use]
    pub fn caused_by(self, cause: Option<Cause>) -> Self {
        Self { cause, ..self }
    }

    /// What caused the change, when it was no person.
    #[must_use]
    pub const fn cause(&self) -> Option<&Cause> {
        self.cause.as_ref()
    }

    /// Begins a part that can be undone on its own: a failed query in it does not spoil the rest. It is kept only when the
    /// whole transaction is kept too.
    pub async fn nested(&self) -> Result<Self, DbErr> {
        Ok(Self {
            inner: self.inner.begin().await?,
            workspace: self.workspace,
            cause: self.cause.clone(),
        })
    }

    /// Keeps what was done.
    pub async fn commit(self) -> Result<(), DbErr> {
        self.inner.commit().await
    }

    /// Undoes what was done.
    pub async fn rollback(self) -> Result<(), DbErr> {
        self.inner.rollback().await
    }

    /// The transaction another module handed to a service, limited to a workspace or not. It fails for one that is not of
    /// this database, as a fake has it.
    pub fn of_caller(transaction: &dyn Transaction) -> Result<&Self, DbErr> {
        let any: &dyn Any = transaction;
        if let Some(tenant) = any.downcast_ref::<TenantTxn>() {
            return Ok(tenant);
        }
        any.downcast_ref()
            .ok_or_else(|| DbErr::Custom("the transaction is not one of this database".to_owned()))
    }
}

impl Transaction for Txn {}

/// A transaction limited to one workspace. Store functions of workspace data take this one, so they cannot run without
/// a scope.
#[derive(Debug)]
pub struct TenantTxn {
    txn: Txn,
    scope: TenantScope,
}

impl TenantTxn {
    /// Whose data it is for. Every query filters by it.
    #[must_use]
    pub const fn scope(&self) -> &TenantScope {
        &self.scope
    }

    /// Says what caused the change, for every event that is sent in it: the cause of the event a job or a consumer works on,
    /// or a new one from a module that acts by itself.
    #[must_use]
    pub fn caused_by(self, cause: Option<Cause>) -> Self {
        Self {
            txn: self.txn.caused_by(cause),
            ..self
        }
    }

    /// Keeps what was done.
    pub async fn commit(self) -> Result<(), DbErr> {
        self.txn.commit().await
    }

    /// Undoes what was done.
    pub async fn rollback(self) -> Result<(), DbErr> {
        self.txn.rollback().await
    }

    /// The transaction another module handed to a service. It fails for one that is not limited to a workspace, so a
    /// service never writes rows of a workspace past their policies.
    pub fn of_caller(transaction: &dyn Transaction) -> Result<&Self, DbErr> {
        let any: &dyn Any = transaction;
        any.downcast_ref().ok_or_else(|| {
            DbErr::Custom("the transaction is not limited to a workspace".to_owned())
        })
    }
}

impl Transaction for TenantTxn {}

impl Deref for TenantTxn {
    type Target = Txn;

    fn deref(&self) -> &Txn {
        &self.txn
    }
}
