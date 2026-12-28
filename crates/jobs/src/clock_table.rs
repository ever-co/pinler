// SPDX-License-Identifier: Apache-2.0
//! The table of tasks that run on a clock: one row for each, with the time of its next turn. The rules of a claim are
//! those of the table of jobs.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::name::{ModuleId, TaskName};
use ever_pinler_db::{Db, DbErr, Txn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{LockBehavior, LockType, OnConflict, Table};
use sea_orm::{ActiveValue, Condition, QueryOrder, QuerySelect};
use sea_orm_migration::schema::{
    boolean, integer, text, text_null, timestamp_with_time_zone, timestamp_with_time_zone_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager};
use time::OffsetDateTime;

use crate::table::readable;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_tasks")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) module: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) name: String,
    pub(crate) available_at: OffsetDateTime,
    pub(crate) turn: i32,
    pub(crate) is_running: bool,
    pub(crate) started_at: Option<OffsetDateTime>,
    pub(crate) ended_at: Option<OffsetDateTime>,
    /// What went wrong in the last turn.
    pub(crate) log: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}

/// The tasks of a server with the time from one turn to the next.
pub(crate) type Tasks = BTreeMap<(ModuleId, TaskName), Duration>;

/// A turn this server works on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Turn {
    pub(crate) task: (ModuleId, TaskName),
    number: i32,
    started_at: OffsetDateTime,
}

#[derive(Clone)]
pub(crate) struct ClockTable {
    db: Db,
    clock: Arc<dyn Clock>,
}

impl ClockTable {
    pub(crate) fn new(db: Db, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    /// Adds the tasks that are new, due at once. One that runs more often than before does not wait for the old time.
    pub(crate) async fn prepare(&self, tasks: &Tasks) -> Result<(), DbErr> {
        let now = self.clock.now();
        let txn = self.db.plain_txn().await?;
        for ((module, name), every) in tasks {
            let row = ActiveModel {
                module: ActiveValue::Set(module.to_string()),
                name: ActiveValue::Set(name.to_string()),
                available_at: ActiveValue::Set(now),
                turn: ActiveValue::Set(0),
                is_running: ActiveValue::Set(false),
                started_at: ActiveValue::Set(None),
                ended_at: ActiveValue::Set(None),
                log: ActiveValue::Set(None),
            };
            let there_already = OnConflict::columns([Column::Module, Column::Name])
                .do_nothing()
                .to_owned();
            Entity::insert(row)
                .on_conflict(there_already)
                .try_insert()
                .exec_without_returning(txn.conn())
                .await?;
            let latest = now + *every;
            Entity::update_many()
                .col_expr(Column::AvailableAt, Expr::value(latest))
                .filter(is(module, name))
                .filter(Column::IsRunning.eq(false))
                .filter(Column::AvailableAt.gt(latest))
                .exec(txn.conn())
                .await?;
        }
        txn.commit().await
    }

    /// Takes the task that is due longest.
    pub(crate) async fn claim(&self, tasks: &Tasks, hold: Duration) -> Result<Option<Turn>, DbErr> {
        if tasks.is_empty() {
            return Ok(None);
        }
        let now = self.clock.now();
        let mut known = Condition::any();
        for (module, name) in tasks.keys() {
            known = known.add(is(module, name));
        }
        let txn = self.db.plain_txn().await?;
        let row = Entity::find()
            .filter(known)
            .filter(Column::AvailableAt.lte(now))
            .order_by_asc(Column::AvailableAt)
            .limit(1)
            .lock_with_behavior(LockType::Update, LockBehavior::SkipLocked)
            .one(txn.conn())
            .await?;
        let found = row.and_then(|row| {
            let mut keys = tasks.keys();
            let task = keys
                .find(|(module, name)| row.module == module.as_str() && row.name == name.as_str());
            Some((task?.clone(), row.turn))
        });
        let Some((task, seen)) = found else {
            txn.commit().await?;
            return Ok(None);
        };
        let turn = Turn {
            task,
            number: seen + 1,
            started_at: now,
        };
        let change = ActiveModel {
            available_at: ActiveValue::Set(now + hold),
            turn: ActiveValue::Set(turn.number),
            is_running: ActiveValue::Set(true),
            started_at: ActiveValue::Set(Some(now)),
            ..Default::default()
        };
        let written = Entity::update_many()
            .set(change)
            .filter(is(&turn.task.0, &turn.task.1))
            .filter(Column::Turn.eq(seen))
            .filter(Column::AvailableAt.lte(now))
            .exec(txn.conn())
            .await?;
        txn.commit().await?;
        Ok((written.rows_affected == 1).then_some(turn))
    }

    pub(crate) async fn renew(&self, turn: &Turn, hold: Duration) -> Result<bool, DbErr> {
        let change = ActiveModel {
            available_at: ActiveValue::Set(self.clock.now() + hold),
            ..Default::default()
        };
        self.write(turn, change).await
    }

    /// The turn is over. The next one is due so long after the start of this one, or after the wait when something went
    /// wrong and that is sooner.
    pub(crate) async fn over(
        &self,
        turn: &Turn,
        every: Duration,
        trouble: Option<(String, Duration)>,
    ) -> Result<bool, DbErr> {
        let now = self.clock.now();
        let regular = turn.started_at + every;
        let (log, wait) = trouble.map_or((None, None), |(log, wait)| (Some(log), Some(wait)));
        let next = wait.map_or(regular, |wait| regular.min(now + wait));
        let change = ActiveModel {
            available_at: ActiveValue::Set(next),
            is_running: ActiveValue::Set(false),
            ended_at: ActiveValue::Set(Some(now)),
            log: ActiveValue::Set(log.as_deref().map(readable)),
            ..Default::default()
        };
        self.write(turn, change).await
    }

    async fn write(&self, turn: &Turn, change: ActiveModel) -> Result<bool, DbErr> {
        let txn = self.db.plain_txn().await?;
        let written = Entity::update_many()
            .set(change)
            .filter(is(&turn.task.0, &turn.task.1))
            .filter(Column::Turn.eq(turn.number))
            .exec(txn.conn())
            .await?;
        txn.commit().await?;
        Ok(written.rows_affected == 1)
    }
}

/// Makes the next turn of a task due now, once this transaction is kept, so work that was just placed does not wait for
/// the clock. A turn that runs at this moment is left alone: what it no longer saw waits for the next one.
pub async fn make_due(
    txn: &Txn,
    module: &ModuleId,
    task: &TaskName,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    Entity::update_many()
        .col_expr(Column::AvailableAt, Expr::value(now))
        .filter(is(module, task))
        .filter(Column::IsRunning.eq(false))
        .filter(Column::AvailableAt.gt(now))
        .exec(txn.conn())
        .await
        .map(drop)
}

fn is(module: &ModuleId, name: &TaskName) -> Condition {
    Condition::all()
        .add(Column::Module.eq(module.as_str()))
        .add(Column::Name.eq(name.as_str()))
}

pub(crate) struct CreateTasks;

impl MigrationName for CreateTasks {
    fn name(&self) -> &'static str {
        "m0002_tasks"
    }
}

#[async_trait]
impl MigrationTrait for CreateTasks {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let tasks = Table::create()
            .table(Entity)
            .col(text(Column::Module))
            .col(text(Column::Name))
            .col(timestamp_with_time_zone(Column::AvailableAt))
            .col(integer(Column::Turn))
            .col(boolean(Column::IsRunning))
            .col(timestamp_with_time_zone_null(Column::StartedAt))
            .col(timestamp_with_time_zone_null(Column::EndedAt))
            .col(text_null(Column::Log))
            .primary_key(
                sea_orm::sea_query::Index::create()
                    .col(Column::Module)
                    .col(Column::Name),
            )
            .to_owned();
        manager.create_table(tasks).await
    }
}
