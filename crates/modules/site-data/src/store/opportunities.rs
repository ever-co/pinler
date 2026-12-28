// SPDX-License-Identifier: Apache-2.0
//! The sums the opportunities are found in: groups over a least number of impressions or clicks, the clicks of pages
//! over four periods, the first day a query was seen, and the pages of queries day by day.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_site_source_api::Day;
use sea_orm::QuerySelect;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, ExprTrait, Func};
use time::Date;

use super::search::{
    Filter, Group, Grouped, Ranges, SumsRow, column, filtered, grouped_select, into_grouped,
    of_filter, sum_in,
};
use crate::domain::days::Days;
use crate::domain::figures::Sums;
use crate::tables::days::search_day;

/// Queries are asked about this many at a time.
const CHUNK: usize = 500;

/// What a group must reach to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Least {
    /// Impressions in the later range.
    Impressions(i64),
    /// Clicks in the earlier range.
    ClicksBefore(i64),
}

/// The groups of the rows that reach `least`.
pub(crate) async fn reaching(
    txn: &TenantTxn,
    filter: &Filter,
    group: Group,
    ranges: Ranges,
    least: Least,
) -> Result<Vec<Grouped>, DbErr> {
    let enough = match least {
        Least::Impressions(count) => sum_in(Some(ranges.after), "impressions", true).gte(count),
        Least::ClicksBefore(count) => sum_in(ranges.before, "clicks", true).gte(count),
    };
    let rows: Vec<SumsRow> = grouped_select(search_day::Entity::find(), txn, filter, group, ranges)
        .having(enough)
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(into_grouped).collect())
}

/// The sums of the rows at each whole position from the first to the tenth over a range. A row's position is its own
/// average, rounded to the nearest whole one as the expected click rate rounds it.
pub(crate) async fn by_position(
    txn: &TenantTxn,
    filter: &Filter,
    range: Days,
) -> Result<Vec<(i32, Sums)>, DbErr> {
    let only = Ranges {
        after: range,
        before: None,
    };
    let average = column("position_sum").div(column("impressions"));
    let rounded = Func::cust(Alias::new("floor")).arg(average.add(Expr::val(0.5_f64)));
    // Grouped by the name of the column: the same expression twice would carry its value twice, and the database
    // would not see them as one.
    let whole_position = Expr::expr(rounded).cast_as(Alias::new("integer"));
    let first_ten = column("position_sum").lt(column("impressions").mul(Expr::val(10.5_f64)));
    let rows: Vec<(i32, i64, i64, f64)> = filtered(search_day::Entity::find(), txn, filter, only)
        .filter(column("impressions").gt(0))
        .filter(first_ten)
        .select_only()
        .column_as(whole_position, "whole_position")
        .column_as(sum_in(Some(range), "clicks", true), "clicks")
        .column_as(sum_in(Some(range), "impressions", true), "impressions")
        .column_as(sum_in(Some(range), "position_sum", false), "position_sum")
        .group_by(column("whole_position"))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let positions = rows
        .into_iter()
        .map(|(position, clicks, impressions, position_sum)| {
            let sums = Sums {
                clicks,
                impressions,
                position_sum,
            };
            (position, sums)
        });
    Ok(positions.collect())
}

/// The clicks of each page in four periods, the oldest first, for the pages with clicks in the oldest.
pub(crate) async fn page_periods(
    txn: &TenantTxn,
    filter: &Filter,
    periods: [Days; 4],
) -> Result<Vec<(String, [i64; 4])>, DbErr> {
    let [first, second, third, fourth] = periods;
    let all = Ranges {
        after: Days {
            first: first.first,
            last: fourth.last,
        },
        before: None,
    };
    let clicks = |days: Days| sum_in(Some(days), "clicks", true);
    let rows: Vec<(String, i64, i64, i64, i64)> =
        filtered(search_day::Entity::find(), txn, filter, all)
            .select_only()
            .column_as(column("page"), "page")
            .column_as(clicks(first), "first")
            .column_as(clicks(second), "second")
            .column_as(clicks(third), "third")
            .column_as(clicks(fourth), "fourth")
            .group_by(column("page"))
            .having(clicks(first).gt(0))
            .into_tuple()
            .all(txn.conn())
            .await?;
    let periods = rows
        .into_iter()
        .map(|(page, one, two, three, four)| (page, [one, two, three, four]));
    Ok(periods.collect())
}

/// The first day each of some queries was seen, on any day the project kept.
pub(crate) async fn first_seen(
    txn: &TenantTxn,
    filter: &Filter,
    queries: &[String],
) -> Result<BTreeMap<String, Day>, DbErr> {
    let mut seen = BTreeMap::new();
    for some in queries.chunks(CHUNK) {
        let rows: Vec<(String, Date)> = of_filter(search_day::Entity::find(), txn, filter)
            .filter(column("query").is_in(some.iter().cloned()))
            .select_only()
            .column_as(column("query"), "query")
            .column_as(Expr::col(search_day::Column::Day).min(), "first")
            .group_by(column("query"))
            .into_tuple()
            .all(txn.conn())
            .await?;
        seen.extend(rows.into_iter().map(|(query, day)| (query, Day(day))));
    }
    Ok(seen)
}

/// The impressions of each page of some queries, day by day.
pub(crate) struct PageDay {
    pub(crate) query: String,
    pub(crate) day: Day,
    pub(crate) page: String,
    pub(crate) impressions: i64,
}

/// The impressions of the pages of some queries on each day of a range.
pub(crate) async fn daily_pages(
    txn: &TenantTxn,
    filter: &Filter,
    range: Days,
    queries: &[String],
) -> Result<Vec<PageDay>, DbErr> {
    let only = Ranges {
        after: range,
        before: None,
    };
    let mut found = Vec::new();
    for some in queries.chunks(CHUNK) {
        let rows: Vec<(String, Date, String, i64)> =
            filtered(search_day::Entity::find(), txn, filter, only)
                .filter(column("query").is_in(some.iter().cloned()))
                .select_only()
                .column_as(column("query"), "query")
                .column_as(column("day"), "day")
                .column_as(column("page"), "page")
                .column_as(sum_in(Some(range), "impressions", true), "impressions")
                .group_by(column("query"))
                .group_by(column("day"))
                .group_by(column("page"))
                .into_tuple()
                .all(txn.conn())
                .await?;
        let days = rows
            .into_iter()
            .map(|(query, day, page, impressions)| PageDay {
                query,
                day: Day(day),
                page,
                impressions,
            });
        found.extend(days);
    }
    Ok(found)
}
