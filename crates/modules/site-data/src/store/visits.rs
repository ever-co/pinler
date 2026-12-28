// SPDX-License-Identifier: Apache-2.0
//! Visit figures summed in the database by a key, the stored channel, the source and the currency, over a range and
//! the range it is compared with.
//!
//! The channel of a source on the answer engine list is decided when the sums are read, so the sums here keep the
//! source beside the stored channel. A measure no row gives stays `NULL`, never 0.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, ExprTrait};
use sea_orm::{FromQueryResult, QuerySelect};

use super::search::{Ranges, Text, column, either, text_condition};
use super::workspace;
use crate::domain::days::Days;
use crate::domain::visits::VisitSums;
use crate::tables::days::visit_day;
use crate::tables::kinds::Channel;

/// Which visit rows count. The channel is chosen after the sums are read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VisitFilter {
    pub(crate) project: Uuid,
    /// The connections whose rows count.
    pub(crate) connections: Vec<Uuid>,
    pub(crate) page: Option<Text>,
    pub(crate) source: Option<Text>,
}

/// What the sums are split by, beside the channel and the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisitKey {
    /// Each day, as `YYYY-MM-DD`.
    Day,
    /// Each landing page.
    Page,
    /// Nothing more: the key is the stored channel.
    Channel,
}

impl VisitKey {
    const fn column(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Page => "page",
            Self::Channel => "channel",
        }
    }
}

/// The sums of one key, stored channel and source, in both ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VisitPart {
    pub(crate) key: String,
    pub(crate) channel: Channel,
    pub(crate) source: Option<String>,
    pub(crate) after: VisitSums,
    pub(crate) before: VisitSums,
}

/// One row of the database: a part in one currency.
#[derive(Debug, FromQueryResult)]
struct PartRow {
    key: String,
    channel: Channel,
    source: Option<String>,
    currency: Option<String>,
    sessions: Option<i64>,
    users: Option<i64>,
    key_events: Option<i64>,
    revenue_micros: Option<i64>,
    sessions_before: Option<i64>,
    users_before: Option<i64>,
    key_events_before: Option<i64>,
    revenue_micros_before: Option<i64>,
}

impl PartRow {
    fn sums(&self, counts: [Option<i64>; 3], revenue: Option<i64>) -> VisitSums {
        let [sessions, users, key_events] = counts;
        let mut money = BTreeMap::new();
        if let (Some(currency), Some(micros)) = (&self.currency, revenue) {
            money.insert(currency.clone(), micros);
        }
        VisitSums {
            sessions,
            users,
            key_events,
            revenue: money,
        }
    }

    fn after(&self) -> VisitSums {
        let counts = [self.sessions, self.users, self.key_events];
        self.sums(counts, self.revenue_micros)
    }

    fn before(&self) -> VisitSums {
        let counts = [
            self.sessions_before,
            self.users_before,
            self.key_events_before,
        ];
        self.sums(counts, self.revenue_micros_before)
    }
}

/// The sum of a column over the days of a range, `NULL` when no row of the range gives it.
fn sum_in(days: Option<Days>, name: &'static str) -> Expr {
    let Some(days) = days else {
        return Expr::val(None::<i64>).cast_as(Alias::new("bigint"));
    };
    let inside = column("day").between(days.first.0, days.last.0);
    let picked = Expr::case(inside, column(name));
    Expr::expr(picked).sum().cast_as(Alias::new("bigint"))
}

/// The parts of the visits of the filter, split by `key`, the stored channel and the source.
pub(crate) async fn parts(
    txn: &TenantTxn,
    filter: &VisitFilter,
    key: VisitKey,
    ranges: Ranges,
) -> Result<Vec<VisitPart>, DbErr> {
    let key_expr = column(key.column()).cast_as(Alias::new("text"));
    let mut select = visit_day::Entity::find()
        .filter(column("workspace_id").eq(workspace(txn)))
        .filter(column("project_id").eq(filter.project))
        .filter(column("connection_id").is_in(filter.connections.iter().copied()))
        .filter(either(ranges));
    if let Some(page) = &filter.page {
        select = select.filter(text_condition("page", page));
    }
    if let Some(source) = &filter.source {
        select = select.filter(text_condition("source", source));
    }
    let measures = [
        ("sessions", "sessions", Some(ranges.after)),
        ("users", "users", Some(ranges.after)),
        ("key_events", "key_events", Some(ranges.after)),
        ("revenue_micros", "revenue_micros", Some(ranges.after)),
        ("sessions", "sessions_before", ranges.before),
        ("users", "users_before", ranges.before),
        ("key_events", "key_events_before", ranges.before),
        ("revenue_micros", "revenue_micros_before", ranges.before),
    ];
    let mut select = select
        .select_only()
        .column_as(key_expr.clone(), "key")
        .column(visit_day::Column::Channel)
        .column(visit_day::Column::Source)
        .column(visit_day::Column::Currency);
    for (name, alias, days) in measures {
        select = select.column_as(sum_in(days, name), alias);
    }
    let rows = select
        .group_by(key_expr)
        .group_by(visit_day::Column::Channel)
        .group_by(visit_day::Column::Source)
        .group_by(visit_day::Column::Currency)
        .into_model::<PartRow>()
        .all(txn.conn())
        .await?;
    Ok(merged(rows))
}

/// The rows of one key, channel and source in each currency, as one part.
fn merged(rows: Vec<PartRow>) -> Vec<VisitPart> {
    type Place = (String, Channel, Option<String>);
    let mut parts: BTreeMap<Place, (VisitSums, VisitSums)> = BTreeMap::new();
    for row in rows {
        let (after, before) = (row.after(), row.before());
        let place = (row.key, row.channel, row.source);
        let kept = parts.entry(place).or_default();
        kept.0 = std::mem::take(&mut kept.0).plus(&after);
        kept.1 = std::mem::take(&mut kept.1).plus(&before);
    }
    let part =
        |((key, channel, source), (after, before)): (Place, (VisitSums, VisitSums))| VisitPart {
            key,
            channel,
            source,
            after,
            before,
        };
    parts.into_iter().map(part).collect()
}
