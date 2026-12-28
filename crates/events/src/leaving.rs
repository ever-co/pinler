// SPDX-License-Identifier: Apache-2.0
//! The events of a workspace that may leave Pinler, in an order that never skips one.
//!
//! An event is written before its change is kept, and a change may take long. So neither its time nor its id says in which
//! order events appear: one from a minute ago can turn up behind one that was read already. Therefore an event gets its
//! number in the list when somebody asks for the list, and only events of changes that are kept can get one. Whoever gives
//! numbers moves the end of the list first, which one at a time can do. So the numbers a reader sees have no gap that is
//! filled later.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::{EventId, WorkspaceId};
use ever_pinler_core::name::{EventType, TableName};
use ever_pinler_db::{DbErr, TableDecl, TenantTxn, Txn, create_workspace_table};
use ever_pinler_events_api::EventEnvelope;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::extension::postgres::{PgExpr as _, PgFunc};
use sea_orm::sea_query::{
    ConditionalStatement as _, ExprTrait as _, Func, Index, OnConflict, Table,
};
use sea_orm::{ActiveValue, QueryOrder as _, QuerySelect as _};
use sea_orm_migration::schema::{big_integer, big_integer_null};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager};

use crate::table::{Column, Entity, Model};

/// What stands in the column of an event that may leave and has no number yet.
pub(crate) const WAITING: i64 = 0;

/// So many events get their number in one go.
const AT_ONCE: u64 = 1_000;

/// So often a reader tries to give numbers while others do the same. Whoever was faster gave them, so nothing is lost.
const TRIES: usize = 5;

/// The number of the last event a workspace gave one.
pub(crate) mod end {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "host_event_ends")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        pub(crate) last: i64,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A place in the list: everything up to it was read. The next question goes on from there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventPlace(pub i64);

impl EventPlace {
    /// Before the oldest event.
    pub const START: Self = Self(0);
}

/// What somebody wants to read of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskLeaving {
    /// From where to go on.
    pub after: EventPlace,
    /// Only these types. Empty: every type.
    pub types: Vec<EventType>,
    /// Only events of this project, which their data names as `projectId`. An event of the whole workspace is of none.
    pub project: Option<Uuid>,
    /// At most so many.
    pub most: u64,
}

/// A part of the list, the oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct LeavingPage {
    /// The events.
    pub events: Vec<EventEnvelope>,
    /// From where to go on. It also passes the events that were not asked for.
    pub place: EventPlace,
    /// Whether there is more to read now.
    pub more: bool,
}

/// The events with these ids that may leave, in the order of their ids. One that is older than a month is gone.
pub(crate) async fn by_ids(txn: &TenantTxn, ids: &[EventId]) -> Result<Vec<EventEnvelope>, DbErr> {
    let ids: Vec<Uuid> = ids.iter().map(|id| id.uuid()).collect();
    let rows = of(txn.scope().workspace())
        .filter(Column::Id.is_in(ids))
        .order_by_asc(Column::Id)
        .all(txn.conn())
        .await?;
    rows.into_iter().map(read).collect()
}

/// A part of the list, or none when it never came as far as the place, as after a backup was put back.
pub(crate) async fn page(txn: &TenantTxn, ask: &AskLeaving) -> Result<Option<LeavingPage>, DbErr> {
    let workspace = txn.scope().workspace();
    let numbered = give_numbers(txn, workspace).await?;
    if ask.after.0 > numbered.last {
        return Ok(None);
    }
    let most = Ord::max(ask.most, 1);
    let mut wanted = of(workspace)
        .filter(Column::Place.gt(Ord::max(ask.after.0, WAITING)))
        .filter(Column::Place.lte(numbered.last));
    if !ask.types.is_empty() {
        let types = ask.types.iter().map(EventType::as_str);
        wanted = wanted.filter(Column::EventType.is_in(types));
    }
    if let Some(project) = ask.project {
        let named = Expr::col(Column::Data).cast_json_field("projectId");
        wanted = wanted.filter(named.eq(project.to_string()));
    }
    let rows = wanted
        .order_by_asc(Column::Place)
        .limit(most)
        .all(txn.conn())
        .await?;
    let is_full = rows.len() as u64 == most;
    let last = rows.last().and_then(|row| row.place);
    let place = last.filter(|_| is_full).unwrap_or(numbered.last);
    let events = rows.into_iter().map(read).collect::<Result<_, _>>()?;
    Ok(Some(LeavingPage {
        events,
        place: EventPlace(place),
        more: place < numbered.last || numbered.more,
    }))
}

/// The events of a workspace that may leave.
fn of(workspace: WorkspaceId) -> Select<Entity> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .filter(Column::Place.is_not_null())
}

fn read(row: Model) -> Result<EventEnvelope, DbErr> {
    EventEnvelope::try_from(row).map_err(|error| DbErr::Custom(error.to_string()))
}

struct Numbered {
    /// The last number of the list. Every event up to it is there to read.
    last: i64,
    /// Whether events are left without a number.
    more: bool,
}

/// Gives a number to the events that have none, the oldest first.
async fn give_numbers(txn: &Txn, workspace: WorkspaceId) -> Result<Numbered, DbErr> {
    let mut last = WAITING;
    for _ in 0..TRIES {
        // The end is read before the events. If it is still the same when it is moved, nobody numbered one of them.
        let end = end::Entity::find()
            .filter(end::Column::WorkspaceId.eq(workspace.uuid()))
            .one(txn.conn())
            .await?;
        last = end.as_ref().map_or(WAITING, |end| end.last);
        let waiting: Vec<Uuid> = Entity::find()
            .select_only()
            .column(Column::Id)
            .filter(Column::WorkspaceId.eq(workspace.uuid()))
            .filter(Column::Place.eq(WAITING))
            .order_by_asc(Column::Id)
            .limit(AT_ONCE)
            .into_tuple()
            .all(txn.conn())
            .await?;
        if waiting.is_empty() {
            return Ok(Numbered { last, more: false });
        }
        let more = waiting.len() as u64 == AT_ONCE;
        let next = last + i64::try_from(waiting.len()).unwrap_or(0);
        if move_end(txn, workspace, end.map(|end| end.last), next).await? {
            number(txn, workspace, last, waiting).await?;
            return Ok(Numbered { last: next, more });
        }
    }
    Ok(Numbered { last, more: true })
}

/// Moves the end of the list, when it still is where it was. Until the transaction ends nobody else can.
async fn move_end(
    txn: &Txn,
    workspace: WorkspaceId,
    from: Option<i64>,
    to: i64,
) -> Result<bool, DbErr> {
    let Some(from) = from else {
        let first = end::ActiveModel {
            workspace_id: ActiveValue::Set(workspace.uuid()),
            last: ActiveValue::Set(to),
        };
        let there_already = OnConflict::column(end::Column::WorkspaceId)
            .do_nothing()
            .to_owned();
        let added = end::Entity::insert(first)
            .on_conflict(there_already)
            .exec_without_returning(txn.conn())
            .await?;
        return Ok(added == 1);
    };
    let moved = end::Entity::update_many()
        .col_expr(end::Column::Last, Expr::value(to))
        .filter(end::Column::WorkspaceId.eq(workspace.uuid()))
        .filter(end::Column::Last.eq(from))
        .exec(txn.conn())
        .await?;
    Ok(moved.rows_affected == 1)
}

/// Writes the numbers after `last`, in the order of the ids.
async fn number(txn: &Txn, workspace: WorkspaceId, last: i64, ids: Vec<Uuid>) -> Result<(), DbErr> {
    let position =
        Func::cust("array_position").args([Expr::val(ids.clone()), Expr::col(Column::Id)]);
    Entity::update_many()
        .col_expr(Column::Place, Expr::val(last).add(position))
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .filter(Expr::col(Column::Id).eq(PgFunc::any(Expr::val(ids))))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Takes the events of a workspace out of its list before they go to another one, where they get new numbers. The list
/// of the other one goes on where it was.
pub(crate) async fn forget_numbers(txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
    Entity::update_many()
        .col_expr(Column::Place, Expr::value(WAITING))
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .filter(Column::Place.is_not_null())
        .exec(txn.conn())
        .await?;
    end::Entity::delete_many()
        .filter(end::Column::WorkspaceId.eq(workspace.uuid()))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// The table with the ends.
pub(crate) const ENDS: TableName = TableName::from_static("host_event_ends");

pub(crate) fn table() -> TableDecl {
    TableDecl::workspace(ENDS).entity(end::Entity)
}

pub(crate) struct AddPlace;

impl MigrationName for AddPlace {
    fn name(&self) -> &'static str {
        "m0004_event_place"
    }
}

#[async_trait]
impl MigrationTrait for AddPlace {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let events = Table::alter()
            .table(Entity)
            .add_column(big_integer_null(Column::Place))
            .to_owned();
        manager.alter_table(events).await?;
        let in_order = Index::create()
            .name("host_events_that_leave")
            .table(Entity)
            .col(Column::WorkspaceId)
            .col(Column::Place)
            .col(Column::Id)
            .and_where(Expr::col(Column::Place).is_not_null())
            .to_owned();
        manager.create_index(in_order).await?;
        let ends = Table::create()
            .table(end::Entity)
            .col(big_integer(end::Column::Last))
            .primary_key(Index::create().col(end::Column::WorkspaceId))
            .to_owned();
        create_workspace_table(manager, ends).await
    }
}
