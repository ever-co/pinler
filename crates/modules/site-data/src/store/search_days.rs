// SPDX-License-Identifier: Apache-2.0
//! What is known of the search or visit days of a range: which no source read, which a source cut at its row limit,
//! and which a source may still change.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_site_source_api::Day;
use sea_orm::QuerySelect;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, ExprTrait};

use super::workspace;
use crate::domain::days::Days;
use crate::tables::days::{day_state, search_total};
use crate::tables::kinds::{Data, DayState};

/// What is known of each day, over all the connections asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DayMarks {
    /// The best a connection did with each day.
    days: BTreeMap<Day, Mark>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mark {
    read: bool,
    cut: bool,
    settled: bool,
}

impl DayMarks {
    /// No connection read the day, or none gave anything for it.
    #[must_use]
    pub(crate) fn not_read(&self, day: Day) -> bool {
        self.days.get(&day).is_none_or(|mark| !mark.read)
    }

    /// A connection stopped at its row limit for the day.
    #[must_use]
    pub(crate) fn cut(&self, day: Day) -> bool {
        self.days.get(&day).is_some_and(|mark| mark.cut)
    }

    /// A connection read the day, and may still change it.
    #[must_use]
    pub(crate) fn fresh(&self, day: Day) -> bool {
        self.days
            .get(&day)
            .is_some_and(|mark| mark.read && !mark.settled)
    }
}

/// What is known of the search days of a range.
pub(crate) async fn day_marks(
    txn: &TenantTxn,
    connections: &[Uuid],
    range: Days,
) -> Result<DayMarks, DbErr> {
    day_marks_of(txn, connections, range, Data::Search).await
}

/// What is known of the days of one kind of data in a range.
pub(crate) async fn day_marks_of(
    txn: &TenantTxn,
    connections: &[Uuid],
    range: Days,
    data: Data,
) -> Result<DayMarks, DbErr> {
    let rows = day_state::Entity::find()
        .filter(day_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(day_state::Column::ConnectionId.is_in(connections.iter().copied()))
        .filter(day_state::Column::Data.eq(data))
        .filter(day_state::Column::Day.between(range.first.0, range.last.0))
        .all(txn.conn())
        .await?;
    let mut marks = DayMarks::default();
    for row in rows {
        let read = matches!(row.state, DayState::Read | DayState::Cut | DayState::Empty);
        let mark = Mark {
            read,
            cut: row.state == DayState::Cut,
            settled: row.settled,
        };
        let kept = marks.days.entry(Day(row.day)).or_insert(Mark {
            read: false,
            cut: false,
            settled: true,
        });
        kept.read |= mark.read;
        kept.cut |= mark.cut;
        if mark.read {
            kept.settled &= mark.settled;
        }
    }
    Ok(marks)
}

/// The newest search day a connection read and the source will not change again.
pub(crate) async fn newest_settled(
    txn: &TenantTxn,
    connections: &[Uuid],
) -> Result<Option<Day>, DbErr> {
    newest_settled_of(txn, connections, Data::Search).await
}

/// How many days of a range one connection read of search data and the source will not change again.
pub(crate) async fn settled_search_days(
    txn: &TenantTxn,
    connection: Uuid,
    days: Days,
) -> Result<u64, DbErr> {
    let read = [DayState::Read, DayState::Cut, DayState::Empty];
    day_state::Entity::find()
        .filter(day_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(day_state::Column::ConnectionId.eq(connection))
        .filter(day_state::Column::Data.eq(Data::Search))
        .filter(day_state::Column::Settled.eq(true))
        .filter(day_state::Column::State.is_in(read))
        .filter(day_state::Column::Day.between(days.first.0, days.last.0))
        .count(txn.conn())
        .await
}

/// The clicks of one connection's web search on the days of a range, the queries the source hides included.
pub(crate) async fn web_clicks(
    txn: &TenantTxn,
    connection: Uuid,
    days: Days,
) -> Result<i64, DbErr> {
    let summed = Expr::col(search_total::Column::Clicks)
        .sum()
        .cast_as(Alias::new("bigint"));
    let clicks: Option<Option<i64>> = search_total::Entity::find()
        .filter(search_total::Column::WorkspaceId.eq(workspace(txn)))
        .filter(search_total::Column::ConnectionId.eq(connection))
        .filter(search_total::Column::SearchType.eq("web"))
        .filter(search_total::Column::Day.between(days.first.0, days.last.0))
        .select_only()
        .column_as(summed, "clicks")
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(clicks.flatten().unwrap_or_default())
}

/// The newest day of one kind of data a connection read and the source will not change again.
pub(crate) async fn newest_settled_of(
    txn: &TenantTxn,
    connections: &[Uuid],
    data: Data,
) -> Result<Option<Day>, DbErr> {
    let read = [DayState::Read, DayState::Cut, DayState::Empty];
    let newest: Option<Option<time::Date>> = day_state::Entity::find()
        .filter(day_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(day_state::Column::ConnectionId.is_in(connections.iter().copied()))
        .filter(day_state::Column::Data.eq(data))
        .filter(day_state::Column::Settled.eq(true))
        .filter(day_state::Column::State.is_in(read))
        .select_only()
        .column_as(Expr::col(day_state::Column::Day).max(), "newest")
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(newest.flatten().map(Day))
}
