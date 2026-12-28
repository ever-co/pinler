// SPDX-License-Identifier: Apache-2.0
//! The search sums of several projects over spans of days that follow each other. Three queries answer it, whatever the
//! number of projects and of spans: the connections, the sums, and the days that were read.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::QuerySelect;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, ExprTrait, Func};
use time::Date;

use super::workspace;
use crate::domain::figures::Sums;
use crate::tables::days::{day_state, search_total};
use crate::tables::kinds::{Data, DayState};
use crate::tables::setup::connection;

/// The name the place of a span has in a query.
const SPAN: &str = "span";

/// Days that follow each other, cut into spans.
#[derive(Debug, Clone)]
pub(crate) struct Spans {
    /// The first day of each span, the oldest first.
    pub(crate) starts: Vec<Date>,
    /// The last day of the last span.
    pub(crate) last: Date,
}

impl Spans {
    /// The days from the first span to the last.
    fn whole(&self) -> (Date, Date) {
        let first = self.starts.first().copied();
        (first.unwrap_or(self.last), self.last)
    }

    /// The place of the span a day falls in, from 1.
    fn place_of(&self, day: Expr) -> Expr {
        let places = Func::cust(Alias::new("width_bucket")).arg(day);
        Expr::expr(places.arg(self.starts.clone()))
    }
}

/// The sums of each span of each project that has a source of search rows. Nothing for a span nobody read a day of.
pub(crate) async fn search_sums(
    txn: &TenantTxn,
    projects: &[Uuid],
    spans: &Spans,
) -> Result<BTreeMap<Uuid, Vec<Option<Sums>>>, DbErr> {
    let sources = sources_of(txn, projects).await?;
    let mut found: BTreeMap<Uuid, Vec<Option<Sums>>> = sources
        .values()
        .map(|project| (*project, vec![None; spans.starts.len()]))
        .collect();
    if found.is_empty() {
        return Ok(found);
    }
    let connections: Vec<Uuid> = sources.keys().copied().collect();
    let mut keep = |project: Uuid, span: i32, sums: Sums| {
        let place = usize::try_from(span - 1).ok();
        let spans = found.get_mut(&project);
        if let Some(kept) = place.zip(spans).and_then(|(place, all)| all.get_mut(place)) {
            *kept = Some(kept.unwrap_or_default().plus(sums));
        }
    };
    for (connection, span) in read_spans(txn, &connections, spans).await? {
        if let Some(project) = sources.get(&connection) {
            keep(*project, span, Sums::default());
        }
    }
    for (project, span, clicks, impressions, position_sum) in
        summed(txn, &connections, projects, spans).await?
    {
        let sums = Sums {
            clicks,
            impressions,
            position_sum,
        };
        keep(project, span, sums);
    }
    Ok(found)
}

/// The project of each connection that gives search rows.
async fn sources_of(txn: &TenantTxn, projects: &[Uuid]) -> Result<BTreeMap<Uuid, Uuid>, DbErr> {
    let rows: Vec<(Uuid, Uuid)> = connection::Entity::find()
        .select_only()
        .column(connection::Column::Id)
        .column(connection::Column::ProjectId)
        .filter(connection::Column::WorkspaceId.eq(workspace(txn)))
        .filter(connection::Column::ProjectId.is_in(projects.iter().copied()))
        .filter(connection::Column::GivesSearch.eq(true))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().collect())
}

/// The spans each connection read at least one day of.
async fn read_spans(
    txn: &TenantTxn,
    connections: &[Uuid],
    spans: &Spans,
) -> Result<BTreeSet<(Uuid, i32)>, DbErr> {
    let (first, last) = spans.whole();
    let read = [DayState::Read, DayState::Cut, DayState::Empty];
    let rows: Vec<(Uuid, i32)> = day_state::Entity::find()
        .select_only()
        .column(day_state::Column::ConnectionId)
        .column_as(spans.place_of(Expr::col(day_state::Column::Day)), SPAN)
        .distinct()
        .filter(day_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(day_state::Column::ConnectionId.is_in(connections.iter().copied()))
        .filter(day_state::Column::Data.eq(Data::Search))
        .filter(day_state::Column::State.is_in(read))
        .filter(day_state::Column::Day.between(first, last))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().collect())
}

/// A project, the place of a span, its clicks, its impressions and the sum of the positions times their impressions.
type Summed = (Uuid, i32, i64, i64, f64);

async fn summed(
    txn: &TenantTxn,
    connections: &[Uuid],
    projects: &[Uuid],
    spans: &Spans,
) -> Result<Vec<Summed>, DbErr> {
    use search_total::Column as T;
    let (first, last) = spans.whole();
    let sum = |column: T, kind: &'static str| Expr::col(column).sum().cast_as(Alias::new(kind));
    search_total::Entity::find()
        .select_only()
        .column(T::ProjectId)
        .column_as(spans.place_of(Expr::col(T::Day)), SPAN)
        .column_as(sum(T::Clicks, "bigint"), "clicks")
        .column_as(sum(T::Impressions, "bigint"), "impressions")
        .column_as(sum(T::PositionSum, "double precision"), "position_sum")
        .filter(T::WorkspaceId.eq(workspace(txn)))
        .filter(T::ProjectId.is_in(projects.iter().copied()))
        .filter(T::ConnectionId.is_in(connections.iter().copied()))
        .filter(T::Day.between(first, last))
        .group_by(T::ProjectId)
        .group_by(Expr::col(Alias::new(SPAN)))
        .into_tuple()
        .all(txn.conn())
        .await
}
