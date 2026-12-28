// SPDX-License-Identifier: Apache-2.0
//! What modules asked to be done with a workspace: erase it, move its data into another one, or fill a demo again. The
//! row is there before the work starts and says when it ended, so what a crash interrupted is finished later. A done
//! row stays: the readiness of a demo server reads that each workspace of the demo was filled once.

use std::collections::BTreeSet;
use std::iter;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TaskName;
use ever_pinler_db::{DbErr, Txn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Table;
use sea_orm::{ActiveValue, QueryOrder, QuerySelect as _};
use sea_orm_migration::schema::{
    integer_null, pk_uuid, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use time::OffsetDateTime;

pub(crate) const TABLE: &str = "host_workspace_orders";

/// The task of the host that carries the orders out.
pub const ORDERS_TASK: TaskName = TaskName::from_static("finish-workspace-orders");

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_workspace_orders")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) kind: String,
    /// The workspace that is erased, emptied or filled. No reference: the row outlives it.
    pub(crate) from_workspace: Uuid,
    pub(crate) to_workspace: Option<Uuid>,
    pub(crate) ordered_at: OffsetDateTime,
    pub(crate) done_at: Option<OffsetDateTime>,
    /// How often it failed. Empty: never.
    pub(crate) failed: Option<i32>,
    /// Why it failed the last time, for whoever runs the installation.
    pub(crate) problem: Option<String>,
    /// Not again before this time.
    pub(crate) next_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}

/// Work that waits until the transaction of the module is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenWork {
    /// Erase this workspace with everything in it.
    Erase(WorkspaceId),
    /// Move everything from one workspace into another, then retire the first.
    Move {
        /// From here.
        from: WorkspaceId,
        /// To here.
        to: WorkspaceId,
    },
    /// Empty this demo workspace and fill it again.
    FillDemo(WorkspaceId),
}

impl OpenWork {
    /// The workspaces it is about.
    pub fn workspaces(self) -> impl Iterator<Item = WorkspaceId> {
        let (_, from, to) = self.parts();
        iter::once(from).chain(to)
    }

    const ERASE: &str = "erase";
    const MOVE: &str = "move";
    const FILL_DEMO: &str = "fill_demo";

    const fn parts(self) -> (&'static str, WorkspaceId, Option<WorkspaceId>) {
        match self {
            Self::Erase(workspace) => (Self::ERASE, workspace, None),
            Self::Move { from, to } => (Self::MOVE, from, Some(to)),
            Self::FillDemo(workspace) => (Self::FILL_DEMO, workspace, None),
        }
    }
}

/// An order that is not done yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenOrder {
    /// Its id.
    pub id: Uuid,
    /// What is to be done.
    pub work: OpenWork,
    /// When it was placed.
    pub ordered_at: OffsetDateTime,
    /// How often it failed.
    pub failed: u32,
    /// Not again before this time.
    pub next_at: Option<OffsetDateTime>,
}

impl TryFrom<Model> for OpenOrder {
    type Error = DbErr;

    fn try_from(row: Model) -> Result<Self, DbErr> {
        let from = WorkspaceId(row.from_workspace);
        let work = match (row.kind.as_str(), row.to_workspace) {
            (OpenWork::ERASE, None) => OpenWork::Erase(from),
            (OpenWork::MOVE, Some(to)) => OpenWork::Move {
                from,
                to: WorkspaceId(to),
            },
            (OpenWork::FILL_DEMO, None) => OpenWork::FillDemo(from),
            (kind, _) => {
                let unknown = format!("order {} asks for {kind}", row.id);
                return Err(DbErr::Type(unknown));
            }
        };
        Ok(Self {
            id: row.id,
            work,
            ordered_at: row.ordered_at,
            failed: row.failed.unwrap_or_default().unsigned_abs(),
            next_at: row.next_at,
        })
    }
}

/// Writes an order down.
pub(crate) async fn place(
    txn: &Txn,
    id: Uuid,
    work: OpenWork,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let (kind, from, to) = work.parts();
    let row = ActiveModel {
        id: ActiveValue::Set(id),
        kind: ActiveValue::Set(kind.to_owned()),
        from_workspace: ActiveValue::Set(from.uuid()),
        to_workspace: ActiveValue::Set(to.map(WorkspaceId::uuid)),
        ordered_at: ActiveValue::Set(now),
        done_at: ActiveValue::Set(None),
        failed: ActiveValue::Set(None),
        problem: ActiveValue::Set(None),
        next_at: ActiveValue::Set(None),
    };
    Entity::insert(row)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Whether an order to fill this demo workspace waits already.
pub(crate) async fn fill_waits(txn: &Txn, demo: WorkspaceId) -> Result<bool, DbErr> {
    let waiting = Entity::find()
        .filter(Column::Kind.eq(OpenWork::FILL_DEMO))
        .filter(Column::FromWorkspace.eq(demo.uuid()))
        .filter(Column::DoneAt.is_null())
        .one(txn.conn())
        .await?;
    Ok(waiting.is_some())
}

/// Whether everything of another workspace is still to come into this one.
pub(crate) async fn move_waits(txn: &Txn, to: WorkspaceId) -> Result<bool, DbErr> {
    let waiting = Entity::find()
        .filter(Column::Kind.eq(OpenWork::MOVE))
        .filter(Column::ToWorkspace.eq(to.uuid()))
        .filter(Column::DoneAt.is_null())
        .one(txn.conn())
        .await?;
    Ok(waiting.is_some())
}

/// Whether each of these demo workspaces was filled at least once.
pub async fn demos_filled(txn: &Txn, demos: &[WorkspaceId]) -> Result<bool, DbErr> {
    let asked = demos.iter().map(|demo| demo.uuid());
    let filled: Vec<Uuid> = Entity::find()
        .select_only()
        .column(Column::FromWorkspace)
        .filter(Column::Kind.eq(OpenWork::FILL_DEMO))
        .filter(Column::FromWorkspace.is_in(asked))
        .filter(Column::DoneAt.is_not_null())
        .into_tuple()
        .all(txn.conn())
        .await?;
    let filled: BTreeSet<Uuid> = filled.into_iter().collect();
    Ok(demos.iter().all(|demo| filled.contains(&demo.uuid())))
}

/// The orders that are not done yet, the oldest first.
pub async fn open_orders(txn: &Txn) -> Result<Vec<OpenOrder>, DbErr> {
    let rows = Entity::find()
        .filter(Column::DoneAt.is_null())
        .order_by_asc(Column::Id)
        .all(txn.conn())
        .await?;
    rows.into_iter().map(OpenOrder::try_from).collect()
}

/// Writes down why an order failed, and when it is tried again.
pub async fn postpone_order(
    txn: &Txn,
    order: &OpenOrder,
    problem: &str,
    next_at: OffsetDateTime,
) -> Result<(), DbErr> {
    Entity::update_many()
        .col_expr(Column::Failed, Expr::value(failed_once_more(order)))
        .col_expr(Column::Problem, Expr::value(problem))
        .col_expr(Column::NextAt, Expr::value(next_at))
        .filter(Column::Id.eq(order.id))
        .filter(Column::DoneAt.is_null())
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Writes down why an order that [`finish_order`] just ended in this transaction could not do what it was for. It is
/// not tried again.
pub async fn give_up_order(txn: &Txn, order: &OpenOrder, problem: &str) -> Result<(), DbErr> {
    Entity::update_many()
        .col_expr(Column::Failed, Expr::value(failed_once_more(order)))
        .col_expr(Column::Problem, Expr::value(problem))
        .filter(Column::Id.eq(order.id))
        .exec(txn.conn())
        .await
        .map(drop)
}

fn failed_once_more(order: &OpenOrder) -> i32 {
    let failed = order.failed.saturating_add(1);
    i32::try_from(failed).unwrap_or(i32::MAX)
}

/// Marks an order as done, in the transaction that does it. False: another server was faster, so there is nothing to do.
/// Asked before the work starts, it keeps two servers from doing it both.
pub async fn finish_order(txn: &Txn, order: Uuid, now: OffsetDateTime) -> Result<bool, DbErr> {
    let done = Entity::update_many()
        .col_expr(Column::DoneAt, Expr::value(now))
        .filter(Column::Id.eq(order))
        .filter(Column::DoneAt.is_null())
        .exec(txn.conn())
        .await?;
    Ok(done.rows_affected == 1)
}

pub(crate) struct AddFailures;

impl MigrationName for AddFailures {
    fn name(&self) -> &'static str {
        "m0003_order_failures"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddFailures {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let orders = Table::alter()
            .table(Entity)
            .add_column(integer_null(Column::Failed))
            .add_column(text_null(Column::Problem))
            .add_column(timestamp_with_time_zone_null(Column::NextAt))
            .to_owned();
        manager.alter_table(orders).await
    }
}

pub(crate) struct CreateOrders;

impl MigrationName for CreateOrders {
    fn name(&self) -> &'static str {
        "m0002_workspace_orders"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateOrders {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let orders = Table::create()
            .table(Entity)
            .col(pk_uuid(Column::Id))
            .col(text(Column::Kind))
            .col(uuid(Column::FromWorkspace))
            .col(uuid_null(Column::ToWorkspace))
            .col(timestamp_with_time_zone(Column::OrderedAt))
            .col(timestamp_with_time_zone_null(Column::DoneAt))
            .to_owned();
        manager.create_table(orders).await
    }
}
