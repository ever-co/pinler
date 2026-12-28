// SPDX-License-Identifier: Apache-2.0
//! The connections of a project, what they read so far, and their imports.

use std::collections::BTreeMap;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_site_source_api::Day;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder, QuerySelect};
use time::{Date, OffsetDateTime};

use super::{change, workspace};
use crate::tables::days::day_state;
use crate::tables::kinds::{ConnectionState, Data, DayState, ImportKind, ImportState};
use crate::tables::setup::connection;
use crate::tables::work::import;

/// What an open import of a disconnected source says.
pub(crate) const DISCONNECTED: &str = "The source was disconnected.";

/// The connections of a project, by plugin.
pub(crate) async fn connections_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Vec<connection::Model>, DbErr> {
    connection::Entity::find()
        .filter(connection::Column::WorkspaceId.eq(workspace(txn)))
        .filter(connection::Column::ProjectId.eq(project))
        .order_by_asc(connection::Column::PluginId)
        .all(txn.conn())
        .await
}

/// The connections of the workspace that are read every day.
pub(crate) async fn read_daily(txn: &TenantTxn) -> Result<Vec<connection::Model>, DbErr> {
    let states = [ConnectionState::FirstImport, ConnectionState::Ready];
    connection::Entity::find()
        .filter(connection::Column::WorkspaceId.eq(workspace(txn)))
        .filter(connection::Column::State.is_in(states))
        .all(txn.conn())
        .await
}

/// The connection of a project to one source.
pub(crate) async fn connection_to(
    txn: &TenantTxn,
    project: Uuid,
    plugin: &str,
) -> Result<Option<connection::Model>, DbErr> {
    connection::Entity::find()
        .filter(connection::Column::WorkspaceId.eq(workspace(txn)))
        .filter(connection::Column::ProjectId.eq(project))
        .filter(connection::Column::PluginId.eq(plugin))
        .one(txn.conn())
        .await
}

/// What a connection reads.
pub(crate) struct Chosen {
    /// The host of the project's site.
    pub(crate) site_host: String,
    /// The source.
    pub(crate) plugin_id: String,
    /// The account of the source the connection reads with: one the workspace saved beside its first, or none for the
    /// first.
    pub(crate) account_id: Option<Uuid>,
    /// The property, as the source names it.
    pub(crate) property: String,
    /// What a person recognises it by.
    pub(crate) property_label: String,
    /// `domain`, `prefix` or `site`.
    pub(crate) scope_kind: &'static str,
    /// The domain, the address or the host.
    pub(crate) scope_value: String,
    /// What the source gives.
    pub(crate) gives_search: bool,
    pub(crate) gives_visits: bool,
    pub(crate) gives_index: bool,
    /// The search engine of its search rows.
    pub(crate) engine: Option<String>,
}

/// Makes the connection of a project to a source, or makes the one it had read again, with what was chosen. It starts
/// with its first import.
pub(crate) async fn connect(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    known: Option<connection::Model>,
    chosen: Chosen,
    now: OffsetDateTime,
) -> Result<connection::Model, DbErr> {
    let mut row = connection::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(workspace(txn)),
        project_id: Set(project),
        site_host: Set(chosen.site_host),
        plugin_id: Set(chosen.plugin_id),
        account_id: Set(chosen.account_id),
        property: Set(chosen.property),
        property_label: Set(chosen.property_label),
        scope_kind: Set(chosen.scope_kind.to_owned()),
        scope_value: Set(chosen.scope_value),
        gives_search: Set(chosen.gives_search),
        gives_visits: Set(chosen.gives_visits),
        gives_index: Set(chosen.gives_index),
        engine: Set(chosen.engine),
        state: Set(ConnectionState::FirstImport),
        state_reason: Set(None),
        revision: Set(1),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let Some(known) = known else {
        return row.insert(txn.conn()).await;
    };
    row.id = Set(known.id);
    row.revision = Set(known.revision.saturating_add(1));
    row.created_at = Set(known.created_at);
    change(txn, row, connection::Column::WorkspaceId).await
}

/// Stops a connection: it reads nothing more, its open imports end, and its rows stay.
pub(crate) async fn disconnect(
    txn: &TenantTxn,
    connection: &connection::Model,
    now: OffsetDateTime,
) -> Result<connection::Model, DbErr> {
    import::Entity::update_many()
        .col_expr(import::Column::State, Expr::value(ImportState::Failed))
        .col_expr(import::Column::Reason, Expr::value(DISCONNECTED))
        .col_expr(import::Column::FinishedAt, Expr::value(now))
        .col_expr(import::Column::UpdatedAt, Expr::value(now))
        .filter(import::Column::WorkspaceId.eq(workspace(txn)))
        .filter(import::Column::ConnectionId.eq(connection.id))
        .filter(import::Column::State.is_in([ImportState::Waiting, ImportState::Running]))
        .exec(txn.conn())
        .await?;
    let mut row: connection::ActiveModel = connection.clone().into();
    row.state = Set(ConnectionState::Off);
    row.state_reason = Set(None);
    row.revision = Set(connection.revision.saturating_add(1));
    row.updated_at = Set(now);
    change(txn, row, connection::Column::WorkspaceId).await
}

/// Removes a connection with every row it read, every day state, import and index state.
pub(crate) async fn erase(txn: &TenantTxn, connection: &connection::Model) -> Result<(), DbErr> {
    connection::Entity::delete_many()
        .filter(connection::Column::WorkspaceId.eq(workspace(txn)))
        .filter(connection::Column::Id.eq(connection.id))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// When the connection got its newest first or daily import.
pub(crate) async fn last_planned(
    txn: &TenantTxn,
    connection: Uuid,
) -> Result<Option<OffsetDateTime>, DbErr> {
    import::Entity::find()
        .select_only()
        .column(import::Column::CreatedAt)
        .filter(import::Column::WorkspaceId.eq(workspace(txn)))
        .filter(import::Column::ConnectionId.eq(connection))
        .filter(import::Column::Kind.is_in([ImportKind::First, ImportKind::Daily]))
        .order_by_desc(import::Column::CreatedAt)
        .into_tuple()
        .one(txn.conn())
        .await
}

/// The newest import of each kind of data of a connection.
pub(crate) async fn latest_imports(
    txn: &TenantTxn,
    connection: Uuid,
) -> Result<BTreeMap<Data, import::Model>, DbErr> {
    let mut latest = BTreeMap::new();
    for data in [Data::Search, Data::Visits] {
        let newest = import::Entity::find()
            .filter(import::Column::WorkspaceId.eq(workspace(txn)))
            .filter(import::Column::ConnectionId.eq(connection))
            .filter(import::Column::Data.eq(data))
            .order_by_desc(import::Column::CreatedAt)
            .order_by_desc(import::Column::Id)
            .limit(1)
            .one(txn.conn())
            .await?;
        if let Some(newest) = newest {
            latest.insert(data, newest);
        }
    }
    Ok(latest)
}

/// How many days of one kind of data a connection has in each state, with the oldest and newest of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DayCounts {
    pub(crate) read: i64,
    pub(crate) cut: i64,
    pub(crate) empty: i64,
    pub(crate) failed: i64,
    /// The oldest day with rows, read or cut.
    pub(crate) oldest: Option<Day>,
    /// The newest day with rows, read or cut.
    pub(crate) newest: Option<Day>,
}

/// What a connection read of one kind of data so far.
pub(crate) async fn day_counts(
    txn: &TenantTxn,
    connection: Uuid,
    data: Data,
) -> Result<DayCounts, DbErr> {
    let rows: Vec<(DayState, i64, Option<Date>, Option<Date>)> = day_state::Entity::find()
        .select_only()
        .column(day_state::Column::State)
        .column_as(day_state::Column::Id.count(), "days")
        .column_as(day_state::Column::Day.min(), "oldest")
        .column_as(day_state::Column::Day.max(), "newest")
        .filter(day_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(day_state::Column::ConnectionId.eq(connection))
        .filter(day_state::Column::Data.eq(data))
        .group_by(day_state::Column::State)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut counts = DayCounts::default();
    for (state, days, oldest, newest) in rows {
        match state {
            DayState::Read => counts.read = days,
            DayState::Cut => counts.cut = days,
            DayState::Empty => counts.empty = days,
            DayState::Failed => counts.failed = days,
            DayState::Waiting => continue,
        }
        if !matches!(state, DayState::Read | DayState::Cut) {
            continue;
        }
        if let Some(day) = oldest.map(Day) {
            counts.oldest = Some(counts.oldest.map_or(day, |known| known.min(day)));
        }
        if let Some(day) = newest.map(Day) {
            counts.newest = Some(counts.newest.map_or(day, |known| known.max(day)));
        }
    }
    Ok(counts)
}

/// Whether a day of a connection was read and the source will not change it again.
pub(crate) async fn is_settled(
    txn: &TenantTxn,
    connection: Uuid,
    data: Data,
    day: Day,
) -> Result<bool, DbErr> {
    let state = super::day_state(txn, connection, data, day).await?;
    let settled = state.is_some_and(|state| {
        state.settled
            && matches!(
                state.state,
                DayState::Read | DayState::Cut | DayState::Empty
            )
    });
    Ok(settled)
}
