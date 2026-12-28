// SPDX-License-Identifier: Apache-2.0
//! Reading and writing the tables of this module. Every function works inside the transaction it is given, and filters
//! by the workspace of that transaction besides the row policy.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_site_source_api::{Day, SearchRow, SearchTotal, SearchType, VisitRow};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{IntoActiveModel, QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::domain::channels::{channel_of, channel_without_words};
use crate::domain::days::Days;
use crate::tables::days::{day_state, search_day, search_total, visit_day};
use crate::tables::kinds::{ConnectionState, Data, DayState, ImportKind, ImportState};
use crate::tables::setup::connection;
use crate::tables::work::import;

pub(crate) mod brand;
pub(crate) mod connections;
pub(crate) mod index;
pub(crate) mod opportunities;
pub(crate) mod search;
pub(crate) mod search_days;
pub(crate) mod spans;
pub(crate) mod visits;

/// Rows go into the database this many at a time.
const BATCH: usize = 1_000;

fn workspace(txn: &TenantTxn) -> Uuid {
    txn.scope().workspace().uuid()
}

/// Writes the changed columns of one row of the workspace. `named` is the column of its table that holds the workspace.
async fn change<A>(
    txn: &TenantTxn,
    row: A,
    named: <A::Entity as EntityTrait>::Column,
) -> Result<<A::Entity as EntityTrait>::Model, DbErr>
where
    A: ActiveModelTrait,
    <A::Entity as EntityTrait>::Model: IntoActiveModel<A>,
{
    A::Entity::update(row)
        .validate()?
        .filter(named.eq(workspace(txn)))
        .exec(txn.conn())
        .await
}

fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn whole(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "impressions of one row stay far below the 52 bits a float holds exactly"
)]
fn position_sum(position: f64, impressions: u64) -> f64 {
    position * impressions as f64
}

/// A connection of this workspace.
pub(crate) async fn connection(
    txn: &TenantTxn,
    id: Uuid,
) -> Result<Option<connection::Model>, DbErr> {
    connection::Entity::find_by_id(id)
        .filter(connection::Column::WorkspaceId.eq(workspace(txn)))
        .one(txn.conn())
        .await
}

/// An import of this workspace.
pub(crate) async fn import(txn: &TenantTxn, id: Uuid) -> Result<Option<import::Model>, DbErr> {
    import::Entity::find_by_id(id)
        .filter(import::Column::WorkspaceId.eq(workspace(txn)))
        .one(txn.conn())
        .await
}

/// What is written when a day was read.
pub(crate) struct Written {
    /// The day.
    pub(crate) day: Day,
    /// The source will not change it again.
    pub(crate) settled: bool,
    /// The source stopped at its row limit, or may not have counted every visit.
    pub(crate) cut: bool,
}

/// One day of search rows of a connection, all search types together.
pub(crate) struct SearchDay {
    /// When, and how.
    pub(crate) written: Written,
    /// The rows that are kept, each with its search type.
    pub(crate) rows: Vec<(SearchType, SearchRow)>,
    /// The totals, each with its search type.
    pub(crate) totals: Vec<(SearchType, SearchTotal)>,
}

/// Replaces the search rows and totals of one day of a connection, and writes what became of the day. The rows of the
/// day stay as they were when the source gave nothing at all: history is kept.
pub(crate) async fn replace_search_day(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    connection: &connection::Model,
    day: SearchDay,
    now: OffsetDateTime,
) -> Result<DayState, DbErr> {
    let date = day.written.day.0;
    if day.rows.is_empty() && day.totals.is_empty() {
        return keep_day(txn, ids, connection, Data::Search, &day.written, now).await;
    }
    search_day::Entity::delete_many()
        .filter(search_day::Column::WorkspaceId.eq(workspace(txn)))
        .filter(search_day::Column::ConnectionId.eq(connection.id))
        .filter(search_day::Column::Day.eq(date))
        .exec(txn.conn())
        .await?;
    search_total::Entity::delete_many()
        .filter(search_total::Column::WorkspaceId.eq(workspace(txn)))
        .filter(search_total::Column::ConnectionId.eq(connection.id))
        .filter(search_total::Column::Day.eq(date))
        .exec(txn.conn())
        .await?;
    let row_count = day.rows.len();
    let rows = day
        .rows
        .into_iter()
        .map(|(search_type, row)| search_day::ActiveModel {
            id: Set(ids.next()),
            workspace_id: Set(connection.workspace_id),
            project_id: Set(connection.project_id),
            connection_id: Set(connection.id),
            day: Set(date),
            search_type: Set(search_type.as_str().to_owned()),
            position_sum: Set(position_sum(row.position, row.impressions)),
            clicks: Set(count(row.clicks)),
            impressions: Set(count(row.impressions)),
            query: Set(row.query),
            page: Set(row.page),
            country: Set(row.country),
            device: Set(row.device.as_str().to_owned()),
            created_at: Set(now),
            updated_at: Set(now),
        });
    insert_all(txn, rows).await?;
    let totals = day
        .totals
        .into_iter()
        .map(|(search_type, total)| search_total::ActiveModel {
            id: Set(ids.next()),
            workspace_id: Set(connection.workspace_id),
            project_id: Set(connection.project_id),
            connection_id: Set(connection.id),
            day: Set(date),
            search_type: Set(search_type.as_str().to_owned()),
            position_sum: Set(position_sum(total.position, total.impressions)),
            clicks: Set(count(total.clicks)),
            impressions: Set(count(total.impressions)),
            country: Set(total.country),
            device: Set(total.device.as_str().to_owned()),
            created_at: Set(now),
            updated_at: Set(now),
        });
    insert_all(txn, totals).await?;
    let state = if day.written.cut {
        DayState::Cut
    } else {
        DayState::Read
    };
    let read = Read {
        state,
        row_count,
        reason: None,
    };
    write_day_state(txn, ids, connection, Data::Search, &day.written, read, now).await?;
    Ok(state)
}

/// Replaces the visit rows of one day of a connection, and writes what became of the day. The rows of the day stay as
/// they were when the source gave nothing.
pub(crate) async fn replace_visit_day(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    connection: &connection::Model,
    written: Written,
    rows: Vec<VisitRow>,
    now: OffsetDateTime,
) -> Result<DayState, DbErr> {
    let date = written.day.0;
    if rows.is_empty() {
        return keep_day(txn, ids, connection, Data::Visits, &written, now).await;
    }
    visit_day::Entity::delete_many()
        .filter(visit_day::Column::WorkspaceId.eq(workspace(txn)))
        .filter(visit_day::Column::ConnectionId.eq(connection.id))
        .filter(visit_day::Column::Day.eq(date))
        .exec(txn.conn())
        .await?;
    let row_count = rows.len();
    let models = rows.into_iter().map(|row| {
        let channel = row
            .channel
            .as_deref()
            .map_or_else(|| channel_without_words(row.source.as_deref()), channel_of);
        let (revenue, currency) = row
            .revenue
            .map(|money| (money.micros, money.currency))
            .unzip();
        visit_day::ActiveModel {
            id: Set(ids.next()),
            workspace_id: Set(connection.workspace_id),
            project_id: Set(connection.project_id),
            connection_id: Set(connection.id),
            day: Set(date),
            page: Set(row.page),
            channel: Set(channel),
            source_channel: Set(row.channel),
            source: Set(row.source),
            sessions: Set(row.sessions.map(count)),
            users: Set(row.users.map(count)),
            key_events: Set(row.key_events.map(count)),
            revenue_micros: Set(revenue),
            currency: Set(currency),
            created_at: Set(now),
            updated_at: Set(now),
        }
    });
    insert_all(txn, models).await?;
    let state = if written.cut {
        DayState::Cut
    } else {
        DayState::Read
    };
    let read = Read {
        state,
        row_count,
        reason: None,
    };
    write_day_state(txn, ids, connection, Data::Visits, &written, read, now).await?;
    Ok(state)
}

async fn insert_all<A>(txn: &TenantTxn, rows: impl Iterator<Item = A>) -> Result<(), DbErr>
where
    A: ActiveModelTrait + Send,
    <A::Entity as EntityTrait>::Model: IntoActiveModel<A>,
{
    let mut rows = rows.peekable();
    while rows.peek().is_some() {
        let batch: Vec<A> = rows.by_ref().take(BATCH).collect();
        A::Entity::insert_many(batch)
            .exec_without_returning(txn.conn())
            .await?;
    }
    Ok(())
}

/// A day the source gave nothing for: one never read is empty, one read before stays as it was.
async fn keep_day(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    connection: &connection::Model,
    data: Data,
    written: &Written,
    now: OffsetDateTime,
) -> Result<DayState, DbErr> {
    let known = day_state(txn, connection.id, data, written.day).await?;
    let read_before = known.as_ref().filter(|known| known.row_count > 0);
    if let Some(known) = read_before {
        return Ok(known.state);
    }
    let read = Read {
        state: DayState::Empty,
        row_count: 0,
        reason: None,
    };
    write_day_state(txn, ids, connection, data, written, read, now).await?;
    Ok(DayState::Empty)
}

/// What became of reading a day.
pub(crate) struct Read {
    /// How it went.
    pub(crate) state: DayState,
    /// The rows kept.
    pub(crate) row_count: usize,
    /// Why it failed, for a person.
    pub(crate) reason: Option<String>,
}

/// What is known of one day of a connection.
pub(crate) async fn day_state(
    txn: &TenantTxn,
    connection: Uuid,
    data: Data,
    day: Day,
) -> Result<Option<day_state::Model>, DbErr> {
    day_state::Entity::find()
        .filter(day_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(day_state::Column::ConnectionId.eq(connection))
        .filter(day_state::Column::Data.eq(data))
        .filter(day_state::Column::Day.eq(day.0))
        .one(txn.conn())
        .await
}

/// Writes what became of reading a day, counting the attempt.
pub(crate) async fn write_day_state(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    connection: &connection::Model,
    data: Data,
    written: &Written,
    read: Read,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let known = day_state(txn, connection.id, data, written.day).await?;
    let attempts = known.as_ref().map_or(0, |known| known.attempts);
    let read_at = (read.state != DayState::Failed).then_some(now);
    let mut row = day_state::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(connection.workspace_id),
        connection_id: Set(connection.id),
        data: Set(data),
        day: Set(written.day.0),
        state: Set(read.state),
        settled: Set(written.settled),
        row_count: Set(whole(read.row_count)),
        attempts: Set(attempts.saturating_add(1)),
        read_at: Set(read_at),
        reason: Set(read.reason),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let Some(known) = known else {
        row.insert(txn.conn()).await?;
        return Ok(());
    };
    row.id = Set(known.id);
    row.created_at = Set(known.created_at);
    if read.state == DayState::Failed {
        row.read_at = Set(known.read_at);
        row.row_count = Set(known.row_count);
        row.settled = Set(known.settled);
    }
    change(txn, row, day_state::Column::WorkspaceId).await?;
    Ok(())
}

/// The oldest day of a connection not settled yet, from `since` on.
pub(crate) async fn oldest_open_day(
    txn: &TenantTxn,
    connection: Uuid,
    data: Data,
    since: Day,
) -> Result<Option<Day>, DbErr> {
    let open = day_state::Entity::find()
        .filter(day_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(day_state::Column::ConnectionId.eq(connection))
        .filter(day_state::Column::Data.eq(data))
        .filter(day_state::Column::Day.gte(since.0))
        .filter(day_state::Column::Settled.eq(false))
        .order_by_asc(day_state::Column::Day)
        .limit(1)
        .one(txn.conn())
        .await?;
    Ok(open.map(|state| Day(state.day)))
}

/// Whether an import of this data of a connection is waiting or running.
pub(crate) async fn has_open_import(
    txn: &TenantTxn,
    connection: Uuid,
    data: Data,
) -> Result<bool, DbErr> {
    let open = import::Entity::find()
        .filter(import::Column::WorkspaceId.eq(workspace(txn)))
        .filter(import::Column::ConnectionId.eq(connection))
        .filter(import::Column::Data.eq(data))
        .filter(import::Column::State.is_in([ImportState::Waiting, ImportState::Running]))
        .count(txn.conn())
        .await?;
    Ok(open > 0)
}

/// Plans an import of these days, to be read from the newest back.
pub(crate) async fn add_import(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    connection: &connection::Model,
    kind: ImportKind,
    data: Data,
    days: Days,
    now: OffsetDateTime,
) -> Result<import::Model, DbErr> {
    import::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(connection.workspace_id),
        connection_id: Set(connection.id),
        kind: Set(kind),
        data: Set(data),
        from_day: Set(days.first.0),
        to_day: Set(days.last.0),
        next_day: Set(Some(days.last.0)),
        state: Set(ImportState::Waiting),
        days_done: Set(0),
        days_total: Set(i32::try_from(days.count()).unwrap_or(i32::MAX)),
        reason: Set(None),
        started_at: Set(None),
        finished_at: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(txn.conn())
    .await
}

/// Moves an import on after a day: to the day before, or to its end.
pub(crate) async fn import_moved_on(
    txn: &TenantTxn,
    import: &import::Model,
    next_day: Option<Day>,
    now: OffsetDateTime,
) -> Result<import::Model, DbErr> {
    let mut row: import::ActiveModel = import.clone().into();
    row.next_day = Set(next_day.map(|day| day.0));
    row.days_done = Set(import.days_done.saturating_add(1).min(import.days_total));
    row.state = Set(if next_day.is_some() {
        ImportState::Running
    } else {
        ImportState::Done
    });
    row.started_at = Set(import.started_at.or(Some(now)));
    row.finished_at = Set(next_day.is_none().then_some(now));
    row.updated_at = Set(now);
    change(txn, row, import::Column::WorkspaceId).await
}

/// Stops an import with the sentence a person reads.
pub(crate) async fn import_failed(
    txn: &TenantTxn,
    import: &import::Model,
    reason: &str,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let mut row: import::ActiveModel = import.clone().into();
    row.state = Set(ImportState::Failed);
    row.reason = Set(Some(reason.to_owned()));
    row.finished_at = Set(Some(now));
    row.updated_at = Set(now);
    change(txn, row, import::Column::WorkspaceId)
        .await
        .map(drop)
}

/// Marks a connection, with the sentence a person reads where there is one.
pub(crate) async fn connection_is(
    txn: &TenantTxn,
    connection: &connection::Model,
    state: ConnectionState,
    reason: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let mut row: connection::ActiveModel = connection.clone().into();
    row.state = Set(state);
    row.state_reason = Set(reason.map(str::to_owned));
    row.revision = Set(connection.revision.saturating_add(1));
    row.updated_at = Set(now);
    change(txn, row, connection::Column::WorkspaceId)
        .await
        .map(drop)
}
