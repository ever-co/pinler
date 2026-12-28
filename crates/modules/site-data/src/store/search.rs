// SPDX-License-Identifier: Apache-2.0
//! Search figures summed in the database: by group, over a range and the range it is compared with, filtered, sorted
//! and paged. Rows are never brought into memory one by one.
//!
//! Without a filter on the query, the page or the brand, figures come from the search totals, which hold the queries a
//! source hides; with one they come from the rows. Both tables share the columns read here, so one query builder serves
//! both.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, ExprTrait, Func, LikeExpr, NullOrdering, Order};
use sea_orm::{Condition, QueryOrder, QuerySelect, Select};

use super::workspace;
use crate::domain::days::Days;
use crate::domain::figures::Sums;
use crate::tables::days::{search_day, search_total};

/// A filter on a text column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Text {
    Contains(String),
    NotContains(String),
    Is(String),
    StartsWith(String),
}

/// Queries that name the brand, or those that do not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Brand {
    /// The terms, in lower case.
    pub(crate) terms: Vec<String>,
    /// True for the brand queries, false for the others.
    pub(crate) wanted: bool,
}

/// Which rows the figures are made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Filter {
    pub(crate) project: Uuid,
    /// The connections whose rows count.
    pub(crate) connections: Vec<Uuid>,
    pub(crate) search_type: Option<String>,
    pub(crate) country: Option<String>,
    pub(crate) device: Option<String>,
    pub(crate) query: Option<Text>,
    pub(crate) page: Option<Text>,
    pub(crate) brand: Option<Brand>,
}

impl Filter {
    /// Whether the figures need the rows: a filter on what only rows hold.
    #[must_use]
    pub(crate) fn needs_rows(&self) -> bool {
        self.query.is_some() || self.page.is_some() || self.brand.is_some()
    }
}

/// What the figures are grouped by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Day,
    Query,
    Page,
    Country,
    Device,
    SearchType,
}

impl Group {
    /// Whether only the rows hold it.
    #[must_use]
    pub(crate) const fn needs_rows(self) -> bool {
        matches!(self, Self::Query | Self::Page)
    }

    const fn column(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Query => "query",
            Self::Page => "page",
            Self::Country => "country",
            Self::Device => "device",
            Self::SearchType => "search_type",
        }
    }
}

/// What the groups are sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Measure {
    Clicks,
    Impressions,
    ClickRate,
    Position,
}

/// How the groups are sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sort {
    pub(crate) measure: Measure,
    /// By the change from the range compared with, instead of the measure itself.
    pub(crate) change: bool,
    pub(crate) descending: bool,
}

/// One group with its sums in the range and in the range it is compared with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Grouped {
    /// The value of the group: a day as `YYYY-MM-DD`, a query, a page, a country, a device or a search type.
    pub(crate) key: String,
    pub(crate) after: Sums,
    pub(crate) before: Sums,
}

/// The ranges summed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ranges {
    pub(crate) after: Days,
    pub(crate) before: Option<Days>,
}

pub(super) fn column(name: &'static str) -> Expr {
    Expr::col(Alias::new(name))
}

/// `LIKE` with its own marks taken literally.
fn literal(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        if matches!(letter, '%' | '_' | '!') {
            escaped.push('!');
        }
        escaped.push(letter);
    }
    escaped
}

fn like(expr: Expr, pattern: String) -> Expr {
    expr.like(LikeExpr::new(pattern).escape('!'))
}

pub(super) fn text_condition(name: &'static str, filter: &Text) -> Expr {
    let lower = || Expr::expr(Func::lower(column(name)));
    match filter {
        Text::Contains(text) => like(lower(), format!("%{}%", literal(&text.to_lowercase()))),
        Text::NotContains(text) => {
            let found = like(lower(), format!("%{}%", literal(&text.to_lowercase())));
            found.not()
        }
        Text::Is(text) => column(name).eq(text.clone()),
        Text::StartsWith(text) => like(column(name), format!("{}%", literal(text))),
    }
}

/// A query that holds a term, or the term without spaces once the spaces of the query are taken out.
fn brand_condition(brand: &Brand) -> Expr {
    if brand.terms.is_empty() {
        return Expr::val(!brand.wanted);
    }
    let lower = || Expr::expr(Func::lower(column("query")));
    let squeezed = || {
        let call = Func::cust(Alias::new("replace"))
            .arg(lower())
            .arg(" ")
            .arg("");
        Expr::expr(call)
    };
    let mut any = Condition::any();
    for term in &brand.terms {
        let key: String = term
            .chars()
            .filter(|letter| !letter.is_whitespace())
            .collect();
        any = any.add(like(lower(), format!("%{}%", literal(term))));
        any = any.add(like(squeezed(), format!("%{}%", literal(&key))));
    }
    let named = Expr::expr(any);
    if brand.wanted { named } else { named.not() }
}

/// The days of both ranges.
pub(super) fn either(ranges: Ranges) -> Condition {
    let in_range = |days: Days| column("day").between(days.first.0, days.last.0);
    let mut either = Condition::any().add(in_range(ranges.after));
    if let Some(before) = ranges.before {
        either = either.add(in_range(before));
    }
    either
}

/// The rows of the filter in the days of both ranges.
pub(super) fn filtered<E: EntityTrait>(
    select: Select<E>,
    txn: &TenantTxn,
    filter: &Filter,
    ranges: Ranges,
) -> Select<E> {
    of_filter(select, txn, filter).filter(either(ranges))
}

/// The rows of the filter on any day.
pub(super) fn of_filter<E: EntityTrait>(
    select: Select<E>,
    txn: &TenantTxn,
    filter: &Filter,
) -> Select<E> {
    let mut select = select
        .filter(column("workspace_id").eq(workspace(txn)))
        .filter(column("project_id").eq(filter.project))
        .filter(column("connection_id").is_in(filter.connections.iter().copied()));
    let exact = [
        ("search_type", &filter.search_type),
        ("country", &filter.country),
        ("device", &filter.device),
    ];
    for (name, value) in exact {
        if let Some(value) = value {
            select = select.filter(column(name).eq(value.clone()));
        }
    }
    if let Some(query) = &filter.query {
        select = select.filter(text_condition("query", query));
    }
    if let Some(page) = &filter.page {
        select = select.filter(text_condition("page", page));
    }
    if let Some(brand) = &filter.brand {
        select = select.filter(brand_condition(brand));
    }
    select
}

/// Nothing, typed as the sum of a column is.
fn zero(whole: bool) -> Expr {
    if whole {
        Expr::val(0_i64)
    } else {
        Expr::val(0.0_f64)
    }
}

/// The sum of a column over the days of a range, as a whole number where the column is one.
pub(super) fn sum_in(days: Option<Days>, name: &'static str, whole: bool) -> Expr {
    let Some(days) = days else {
        return zero(whole);
    };
    let inside = column("day").between(days.first.0, days.last.0);
    let picked = Expr::case(inside, column(name)).finally(zero(whole));
    let kind = if whole { "bigint" } else { "double precision" };
    Expr::expr(picked)
        .sum()
        .if_null(zero(whole))
        .cast_as(Alias::new(kind))
}

/// The expression a measure is sorted by, in a range.
fn measure_in(days: Option<Days>, measure: Measure) -> Expr {
    let impressions = || sum_in(days, "impressions", true);
    let as_float = |expr: Expr| expr.cast_as(Alias::new("double precision"));
    let per_impression = |numerator: Expr| {
        let below = Expr::expr(Func::cust(Alias::new("nullif")).arg(impressions()).arg(0));
        as_float(numerator).div(below)
    };
    match measure {
        Measure::Clicks => sum_in(days, "clicks", true),
        Measure::Impressions => impressions(),
        Measure::ClickRate => per_impression(sum_in(days, "clicks", true)),
        Measure::Position => per_impression(sum_in(days, "position_sum", false)),
    }
}

fn sort_expr(ranges: Ranges, sort: Sort) -> Expr {
    let after = measure_in(Some(ranges.after), sort.measure);
    if !sort.change {
        return after;
    }
    let before = measure_in(ranges.before, sort.measure);
    after.sub(before)
}

/// One row of the database: the key and the six sums.
pub(super) type SumsRow = (String, i64, i64, f64, i64, i64, f64);

pub(super) fn grouped_select<E: EntityTrait>(
    select: Select<E>,
    txn: &TenantTxn,
    filter: &Filter,
    group: Group,
    ranges: Ranges,
) -> Select<E> {
    let key = column(group.column()).cast_as(Alias::new("text"));
    filtered(select, txn, filter, ranges)
        .select_only()
        .column_as(key.clone(), "key")
        .column_as(sum_in(Some(ranges.after), "clicks", true), "clicks")
        .column_as(
            sum_in(Some(ranges.after), "impressions", true),
            "impressions",
        )
        .column_as(
            sum_in(Some(ranges.after), "position_sum", false),
            "position_sum",
        )
        .column_as(sum_in(ranges.before, "clicks", true), "clicks_before")
        .column_as(
            sum_in(ranges.before, "impressions", true),
            "impressions_before",
        )
        .column_as(
            sum_in(ranges.before, "position_sum", false),
            "position_sum_before",
        )
        .group_by(key)
}

pub(super) fn into_grouped(row: SumsRow) -> Grouped {
    let (key, clicks, impressions, position_sum, clicks_before, impressions_before, sum_before) =
        row;
    Grouped {
        key,
        after: Sums {
            clicks,
            impressions,
            position_sum,
        },
        before: Sums {
            clicks: clicks_before,
            impressions: impressions_before,
            position_sum: sum_before,
        },
    }
}

/// A page of groups, sorted, with the number of groups in all.
pub(crate) struct GroupPage {
    pub(crate) groups: Vec<Grouped>,
    pub(crate) total: u64,
}

/// The groups of the figures, one page of them, from the rows when `rows` is true or the filter or the group needs them,
/// else from the totals.
pub(crate) async fn groups(
    txn: &TenantTxn,
    filter: &Filter,
    group: Group,
    ranges: Ranges,
    sort: Sort,
    page: (u64, u64),
    rows: bool,
) -> Result<GroupPage, DbErr> {
    if rows || filter.needs_rows() || group.needs_rows() {
        let select = grouped_select(search_day::Entity::find(), txn, filter, group, ranges);
        let total = count_groups(search_day::Entity::find(), txn, filter, group, ranges).await?;
        let rows = sorted(select, ranges, sort, page)
            .into_tuple()
            .all(txn.conn())
            .await?;
        return Ok(GroupPage {
            groups: rows.into_iter().map(into_grouped).collect(),
            total,
        });
    }
    let select = grouped_select(search_total::Entity::find(), txn, filter, group, ranges);
    let total = count_groups(search_total::Entity::find(), txn, filter, group, ranges).await?;
    let rows = sorted(select, ranges, sort, page)
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(GroupPage {
        groups: rows.into_iter().map(into_grouped).collect(),
        total,
    })
}

fn sorted<E: EntityTrait>(
    select: Select<E>,
    ranges: Ranges,
    sort: Sort,
    page: (u64, u64),
) -> Select<E> {
    let order = if sort.descending {
        Order::Desc
    } else {
        Order::Asc
    };
    let (limit, offset) = page;
    select
        .order_by_with_nulls(sort_expr(ranges, sort), order, NullOrdering::Last)
        .order_by_asc(column("key"))
        .limit(limit)
        .offset(offset)
}

async fn count_groups<E: EntityTrait>(
    select: Select<E>,
    txn: &TenantTxn,
    filter: &Filter,
    group: Group,
    ranges: Ranges,
) -> Result<u64, DbErr> {
    let distinct = column(group.column()).count_distinct();
    let counted: Option<i64> = filtered(select, txn, filter, ranges)
        .select_only()
        .column_as(distinct, "groups")
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(counted
        .and_then(|count| u64::try_from(count).ok())
        .unwrap_or(0))
}

/// The sums of the whole range and of the range compared with, from the totals or from the rows as the filter needs.
pub(crate) async fn totals(
    txn: &TenantTxn,
    filter: &Filter,
    ranges: Ranges,
    from_rows: bool,
) -> Result<Grouped, DbErr> {
    let constant = Expr::val("all").cast_as(Alias::new("text"));
    // A constant beside the sums: the query has no group, so it is allowed and is never empty.
    let row: Option<SumsRow> = if from_rows {
        sums_select(search_day::Entity::find(), txn, filter, ranges, constant)
            .into_tuple()
            .one(txn.conn())
            .await?
    } else {
        sums_select(search_total::Entity::find(), txn, filter, ranges, constant)
            .into_tuple()
            .one(txn.conn())
            .await?
    };
    let empty = (String::new(), 0, 0, 0.0, 0, 0, 0.0);
    Ok(into_grouped(row.unwrap_or(empty)))
}

fn sums_select<E: EntityTrait>(
    select: Select<E>,
    txn: &TenantTxn,
    filter: &Filter,
    ranges: Ranges,
    key: Expr,
) -> Select<E> {
    filtered(select, txn, filter, ranges)
        .select_only()
        .column_as(key, "key")
        .column_as(sum_in(Some(ranges.after), "clicks", true), "clicks")
        .column_as(
            sum_in(Some(ranges.after), "impressions", true),
            "impressions",
        )
        .column_as(
            sum_in(Some(ranges.after), "position_sum", false),
            "position_sum",
        )
        .column_as(sum_in(ranges.before, "clicks", true), "clicks_before")
        .column_as(
            sum_in(ranges.before, "impressions", true),
            "impressions_before",
        )
        .column_as(
            sum_in(ranges.before, "position_sum", false),
            "position_sum_before",
        )
}

/// The groups with at least `least` clicks in one of the two ranges, the biggest change of clicks first.
pub(crate) async fn movers(
    txn: &TenantTxn,
    filter: &Filter,
    group: Group,
    ranges: Ranges,
    least: i64,
    most: u64,
) -> Result<Vec<Grouped>, DbErr> {
    let after = sum_in(Some(ranges.after), "clicks", true);
    let before = sum_in(ranges.before, "clicks", true);
    let enough = Condition::any()
        .add(after.clone().gte(least))
        .add(before.clone().gte(least));
    let change = Expr::expr(Func::abs(after.sub(before)));
    let rows: Vec<SumsRow> = grouped_select(search_day::Entity::find(), txn, filter, group, ranges)
        .having(enough)
        .order_by(change, Order::Desc)
        .order_by_asc(column("key"))
        .limit(most)
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(into_grouped).collect())
}

/// The impressions of each page of some queries in each range.
pub(crate) struct QueryPage {
    pub(crate) query: String,
    pub(crate) page: String,
    pub(crate) after: i64,
    pub(crate) before: i64,
}

/// The pages of some queries with their impressions in both ranges.
pub(crate) async fn pages_of_queries(
    txn: &TenantTxn,
    filter: &Filter,
    ranges: Ranges,
    queries: &[String],
) -> Result<Vec<QueryPage>, DbErr> {
    let mut found = Vec::new();
    for some in queries.chunks(500) {
        let rows: Vec<(String, String, i64, i64)> =
            filtered(search_day::Entity::find(), txn, filter, ranges)
                .filter(column("query").is_in(some.iter().cloned()))
                .select_only()
                .column_as(column("query"), "query")
                .column_as(column("page"), "page")
                .column_as(sum_in(Some(ranges.after), "impressions", true), "after")
                .column_as(sum_in(ranges.before, "impressions", true), "before")
                .group_by(column("query"))
                .group_by(column("page"))
                .into_tuple()
                .all(txn.conn())
                .await?;
        let pages = rows
            .into_iter()
            .map(|(query, page, after, before)| QueryPage {
                query,
                page,
                after,
                before,
            });
        found.extend(pages);
    }
    Ok(found)
}
