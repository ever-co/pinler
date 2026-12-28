// SPDX-License-Identifier: Apache-2.0
//! The sums behind the points of a chart. A year of a large project is more than a million rows of its days, so the
//! database adds them up, from the weeks where whole ones are in the period, and hands over a row a company and point.
//!
//! The share of a pair at a point needs two tables: what its answers name, and how many were read. Each is added up by
//! itself, and only then are the two put side by side. In one step both had to be sorted together on disk, which took
//! several times as long. Which days a pair keeps for a later point is worked out here, from the days it was read on.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::extension::postgres::PgFunc;
use sea_orm::sea_query::{
    Alias, CommonTableExpression, Expr, ExprTrait as _, Func, JoinType, Query, SelectStatement,
    SimpleExpr, UnionType, WithClause, WithQuery,
};
use sea_orm::{Condition, FromQueryResult, QuerySelect as _};
use time::{Date, Duration};

use crate::domain::days::Pair;
use crate::domain::figures::CompanyPeriod;
use crate::domain::trend::{CompanySums, Days, KEPT, PointSums, ReadOn, Step, calendar, standing};
use crate::store::counted::{Counted, PAIR, Table, monday};
use crate::store::figures::Filter;
use crate::tables::setup::company;

/// The rows of a table that a statement adds up.
const ROWS: &str = "rows";
/// The days that pairs keep as a list of values, and the names such a list gives its columns.
const STANDS: &str = "stands";
const LISTED: [&str; 5] = ["column1", "column2", "column3", "column4", "column5"];
/// The rows of a point and pair that the shares are made of.
const EACH: &str = "each";
/// The most companies one statement has columns for, and the most kept days one looks up.
const COMPANIES: usize = 40;
const KEPT_DAYS: usize = 2_000;

/// What a chart is made of.
pub(crate) struct Chart<'a> {
    pub(crate) workspace: Uuid,
    pub(crate) project: Uuid,
    pub(crate) filter: &'a Filter,
    pub(crate) days: Days,
}

/// What a chart shows.
#[derive(Debug, Default)]
pub(crate) struct Charted {
    /// The points that have answers.
    pub(crate) points: BTreeMap<Date, PointSums>,
    /// The companies over all the days, each day counted once: the figures of the overview for the same days.
    pub(crate) whole: PointSums,
}

impl Charted {
    fn add(&mut self, point: Date, own: bool, company: Uuid, sums: &CompanySums) {
        let point = self.points.entry(point).or_default();
        let whole = own.then_some(&mut self.whole);
        for to in std::iter::once(point).chain(whole) {
            to.companies.entry(company).or_default().add(sums);
        }
    }
}

/// What is added up of the companies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sums<'a> {
    /// The share of its answers in which each pair names these companies, and the pairs that looked for them.
    Shares(&'a [Uuid]),
    /// The same of every company that is named at all.
    AllShares,
    /// How often these companies are named, and in which place and tone.
    Counts(&'a [Uuid]),
}

/// What a chart is split by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Prompt,
    Engine,
    Country,
}

impl Part {
    const fn column(self) -> &'static str {
        match self {
            Self::Prompt => "prompt_id",
            Self::Engine => "engine_id",
            Self::Country => "country",
        }
    }
}

/// A day whose answers a pair keeps for a later point.
#[derive(Debug, Clone, PartialEq, Eq)]
struct KeptDay {
    point: Date,
    day: Date,
    pair: Pair,
}

/// Which days of the tables are added up.
#[derive(Debug, Clone, Copy)]
enum Standing<'a> {
    /// Every day, on its own point.
    Own,
    /// These days, on the points they are kept for.
    Kept(&'a [KeptDay]),
}

fn of(table: &'static str, column: &'static str) -> Expr {
    Expr::col((table, column))
}

fn whole(sum: impl Into<Expr>) -> SimpleExpr {
    Func::cast_as(Func::sum(sum), Alias::new("bigint")).into()
}

fn numbered(column: &str, place: usize) -> Alias {
    Alias::new(format!("{column}_{place}"))
}

/// The share of the answers of each pair or point that name each company, summed, and how many have answers read for it.
fn add_shares(rows: &mut SelectStatement, companies: &[Uuid]) {
    for place in 0..companies.len() {
        let real = |column| {
            let column = Expr::col(numbered(column, place));
            column.cast_as(Alias::new("double precision"))
        };
        let share = real("named").div(real("answers"));
        let answers = Expr::col(numbered("answers", place));
        rows.expr_as(share.sum(), numbered("weight", place))
            .expr_as(answers.count(), numbered("pairs", place));
    }
}

impl Chart<'_> {
    fn step(&self) -> Step {
        Step::of(self.days.from, self.days.to)
    }

    fn counted(&self, days: Days) -> Counted<'_> {
        Counted::of(self.workspace, self.project, self.filter, days)
    }

    /// The days before the first point whose answers may be kept for it.
    fn before(&self) -> Days {
        Days {
            from: self.days.from.saturating_sub(Duration::days(KEPT)),
            to: self.days.from.saturating_sub(Duration::DAY),
        }
    }

    /// The rows of a table that stand on the points of the chart, each with its point.
    fn rows(
        &self,
        table: Table,
        columns: &[&'static str],
        standing: Standing<'_>,
    ) -> SelectStatement {
        let mut stands = Query::select();
        let kept = match standing {
            Standing::Own => {
                let day = of(ROWS, "day");
                let point = match self.step() {
                    Step::Day => day,
                    Step::Week => monday(day),
                };
                let rows = self.counted(self.days).rows(table, columns);
                return stands
                    .expr_as(point, "point")
                    .from_subquery(rows, ROWS)
                    .to_owned();
            }
            Standing::Kept(kept) => kept,
        };
        let days = kept.iter().map(|one| {
            let pair = one.pair.clone();
            (one.point, one.day, pair.prompt, pair.engine, pair.country)
        });
        let list = Query::select()
            .columns(LISTED)
            .from_values(days, "days")
            .to_owned();
        let same = ["day"].into_iter().chain(PAIR).zip(&LISTED[1..]);
        let same = same.fold(Condition::all(), |same, (column, listed)| {
            same.add(of(ROWS, column).equals((STANDS, *listed)))
        });
        // A kept day is a day also within a week, so it is read from the days.
        let these = Days {
            from: self.before().from,
            to: self.days.to,
        };
        let rows = Counted::by_day(self.workspace, self.project, self.filter, these);
        stands
            .expr_as(of(STANDS, LISTED[0]), "point")
            .from_subquery(rows.rows(table, columns), ROWS)
            .join_subquery(JoinType::InnerJoin, list, STANDS, same)
            .to_owned()
    }

    /// The answers read of each pair on each of its days, put on the points they stand on. Gives the days that are kept.
    async fn add_answers(
        &self,
        txn: &TenantTxn,
        points: &mut BTreeMap<Date, PointSums>,
    ) -> Result<Vec<KeptDay>, DbErr> {
        let days = self.counted(self.days).after(self.before());
        let list = |column| PgFunc::array_agg(Expr::col(column));
        let read = Query::select()
            .columns(PAIR)
            .expr_as(list("day"), "days")
            .expr_as(list("read"), "read")
            .expr_as(list("last"), "last")
            .from_subquery(days.read(), ROWS)
            .group_by_columns(PAIR)
            .to_owned();
        let calendar = calendar(self.days.from, self.days.to, self.step());
        let mut kept = Vec::new();
        for row in txn.conn().query_all(&read).await? {
            let row = PairReads::from_query_result(&row, "")?;
            let read = row.read.into_iter().zip(row.last);
            let read = read.map(|(all, last)| ReadOn { all, last });
            let read: BTreeMap<Date, ReadOn> = row.days.into_iter().zip(read).collect();
            let pair = Pair {
                prompt: row.prompt_id,
                engine: row.engine_id,
                country: row.country,
            };
            for (one, answers) in standing(&read, &calendar) {
                let point = points.entry(one.point).or_default();
                point.answers += i64::from(answers);
                if one.until.is_some() {
                    point.kept += 1;
                    kept.push(KeptDay {
                        point: one.point,
                        day: one.day,
                        pair: pair.clone(),
                    });
                }
            }
        }
        Ok(kept)
    }

    /// A table added up by point and pair, with a sum for each company, numbered by its place.
    fn by_pair(
        &self,
        table: Table,
        standing: Standing<'_>,
        companies: &[Uuid],
        sum: &'static str,
    ) -> SelectStatement {
        let by = table.of().into_iter().chain([sum]);
        let by: Vec<&str> = by.collect();
        let mut pairs = self.rows(table, &by, standing);
        pairs
            .columns(PAIR.map(|column| (ROWS, column)))
            .group_by_col("point")
            .group_by_columns(PAIR.map(|column| (ROWS, column)));
        for (place, company) in companies.iter().enumerate() {
            let is_it = match table {
                Table::Told => of(ROWS, "company_id").eq(*company),
                Table::Pairs | Table::Reads => {
                    Expr::val(*company).eq(PgFunc::any(of(ROWS, "companies")))
                }
            };
            let of_it = Expr::case(is_it, of(ROWS, sum));
            pairs.expr_as(Func::sum(of_it), numbered(sum, place));
        }
        pairs
    }

    /// The two tables side by side: a row a point and pair.
    fn each(&self, standing: Standing<'_>, companies: &[Uuid]) -> SelectStatement {
        let reads = self.by_pair(Table::Reads, standing, companies, "answers");
        let mut told = self.by_pair(Table::Told, standing, companies, "named");
        let these = of(ROWS, "company_id");
        told.and_where(these.is_in(companies.iter().copied()));
        let same = PAIR.into_iter().chain(["point"]);
        let same = same.fold(Condition::all(), |same, column| {
            same.add(of("told", column).equals(("reads", column)))
        });
        let mut each = Query::select();
        each.column(("reads", "point"))
            .columns(PAIR.map(|column| ("reads", column)))
            .from_subquery(reads, "reads")
            .join_subquery(JoinType::LeftJoin, told, "told", same);
        for place in 0..companies.len() {
            for sum in ["answers", "named"] {
                each.column(numbered(sum, place));
            }
        }
        each
    }

    /// For each company the share of its answers in which each pair names it, summed over the pairs, and the pairs with an
    /// answer read for it: a row a point, and for the days of the chart themselves one without a point, for all of them.
    fn shares(&self, standing: Standing<'_>, companies: &[Uuid]) -> WithQuery {
        let mut shares = Query::select();
        shares.column("point").from(EACH).group_by_col("point");
        add_shares(&mut shares, companies);
        if matches!(standing, Standing::Own) {
            let mut pairs = Query::select();
            pairs.columns(PAIR).from(EACH).group_by_columns(PAIR);
            for place in 0..companies.len() {
                for sum in ["answers", "named"] {
                    let of_all = Expr::col(numbered(sum, place)).sum();
                    pairs.expr_as(of_all, numbered(sum, place));
                }
            }
            let mut whole = Query::select();
            let no_point = Expr::val(None::<Date>).cast_as(Alias::new("date"));
            whole
                .expr_as(no_point, "point")
                .from_subquery(pairs, "whole");
            add_shares(&mut whole, companies);
            shares.union(UnionType::All, whole);
        }
        let each = CommonTableExpression::new()
            .table_name(EACH)
            .query(self.each(standing, companies))
            .to_owned();
        WithClause::new().cte(each).to_owned().query(shares)
    }

    /// How often each of these companies is named, and in which place and tone.
    fn counts(&self, standing: Standing<'_>, companies: &[Uuid]) -> SelectStatement {
        let columns: Vec<&str> = ["company_id"].into_iter().chain(COUNTS).collect();
        let mut sums = self.rows(Table::Told, &columns, standing);
        sums.column((ROWS, "company_id"))
            .and_where(of(ROWS, "company_id").is_in(companies.iter().copied()))
            .group_by_col("point")
            .group_by_col((ROWS, "company_id"));
        for name in COUNTS {
            sums.expr_as(whole(of(ROWS, name)), name);
        }
        sums
    }

    /// The companies that any of the days names.
    async fn named(&self, txn: &TenantTxn) -> Result<Vec<Uuid>, DbErr> {
        let days = self.counted(self.days).after(self.before());
        let told = Query::select()
            .expr(Expr::val(1_i32))
            .from_subquery(days.rows(Table::Told, &["company_id", "named"]), ROWS)
            .and_where(of(ROWS, "named").gt(0))
            .and_where(of(ROWS, "company_id").equals((company::Entity, company::Column::Id)))
            .to_owned();
        let named = company::Entity::find()
            .select_only()
            .column(company::Column::Id)
            .filter(company::Column::WorkspaceId.eq(self.workspace))
            .filter(company::Column::ProjectId.eq(self.project))
            .filter(Expr::exists(told));
        named.into_tuple().all(txn.conn()).await
    }

    pub(crate) async fn sums(&self, txn: &TenantTxn, sums: Sums<'_>) -> Result<Charted, DbErr> {
        let mut chart = Charted::default();
        let kept = self.add_answers(txn, &mut chart.points).await?;
        let named = match sums {
            Sums::AllShares => self.named(txn).await?,
            Sums::Shares(companies) | Sums::Counts(companies) => companies.to_vec(),
        };
        let kept = kept.chunks(KEPT_DAYS).map(Standing::Kept);
        for standing in std::iter::once(Standing::Own).chain(kept) {
            if matches!(sums, Sums::Counts(_)) {
                self.add_counts(txn, standing, &named, &mut chart).await?;
                continue;
            }
            for companies in named.chunks(COMPANIES) {
                self.add_shares(txn, standing, companies, &mut chart)
                    .await?;
            }
        }
        Ok(chart)
    }

    async fn add_shares(
        &self,
        txn: &TenantTxn,
        standing: Standing<'_>,
        companies: &[Uuid],
        chart: &mut Charted,
    ) -> Result<(), DbErr> {
        let shares = self.shares(standing, companies);
        for row in txn.conn().query_all(&shares).await? {
            let point: Option<Date> = row.try_get("", "point")?;
            let to = match point {
                Some(point) => chart.points.entry(point).or_default(),
                None => &mut chart.whole,
            };
            for (place, company) in companies.iter().enumerate() {
                let pairs: i64 = row.try_get("", &format!("pairs_{place}"))?;
                if pairs == 0 {
                    continue;
                }
                // Empty where no pair names it.
                let weight: Option<f64> = row.try_get("", &format!("weight_{place}"))?;
                let sums = CompanySums {
                    weight: weight.unwrap_or_default(),
                    pairs,
                    counts: CompanyPeriod::default(),
                };
                to.companies.entry(*company).or_default().add(&sums);
            }
        }
        Ok(())
    }

    /// The share of the answers that name a company, for each prompt, engine or country alone: a row a point and part.
    fn by_part(&self, standing: Standing<'_>, part: Part, company: Uuid) -> SelectStatement {
        let mut parts = Query::select();
        parts
            .column("point")
            .expr_as(Expr::col(part.column()).cast_as(Alias::new("text")), "part")
            .from_subquery(self.each(standing, &[company]), EACH)
            .group_by_col("point")
            .group_by_col(part.column());
        add_shares(&mut parts, &[company]);
        parts
    }

    /// The sums of a company at each point, for each prompt, engine or country alone.
    pub(crate) async fn parts(
        &self,
        txn: &TenantTxn,
        part: Part,
        company: Uuid,
    ) -> Result<Vec<(Date, String, CompanySums)>, DbErr> {
        let kept = self.add_answers(txn, &mut BTreeMap::new()).await?;
        let kept = kept.chunks(KEPT_DAYS).map(Standing::Kept);
        let mut found = Vec::new();
        for standing in std::iter::once(Standing::Own).chain(kept) {
            let parts = self.by_part(standing, part, company);
            for row in txn.conn().query_all(&parts).await? {
                let row = Parts::from_query_result(&row, "")?;
                let sums = CompanySums {
                    weight: row.weight_0.unwrap_or_default(),
                    pairs: row.pairs_0,
                    counts: CompanyPeriod::default(),
                };
                found.push((row.point, row.part, sums));
            }
        }
        Ok(found)
    }

    async fn add_counts(
        &self,
        txn: &TenantTxn,
        standing: Standing<'_>,
        companies: &[Uuid],
        chart: &mut Charted,
    ) -> Result<(), DbErr> {
        let own = matches!(standing, Standing::Own);
        let counts = self.counts(standing, companies);
        for row in txn.conn().query_all(&counts).await? {
            let row = Counts::from_query_result(&row, "")?;
            let sums = CompanySums {
                counts: row.counts(),
                ..CompanySums::default()
            };
            chart.add(row.point, own, row.company_id, &sums);
        }
        Ok(())
    }
}

/// The counts behind a place and a tone.
const COUNTS: [&str; 7] = [
    "named",
    "placed",
    "position_sum",
    "positive",
    "neutral",
    "mixed",
    "negative",
];

#[derive(FromQueryResult)]
struct PairReads {
    prompt_id: Uuid,
    engine_id: Uuid,
    country: String,
    days: Vec<Date>,
    read: Vec<i32>,
    last: Vec<i32>,
}

#[derive(FromQueryResult)]
struct Parts {
    point: Date,
    part: String,
    /// Empty where no pair names the company.
    weight_0: Option<f64>,
    pairs_0: i64,
}

#[derive(FromQueryResult)]
struct Counts {
    point: Date,
    company_id: Uuid,
    named: i64,
    placed: i64,
    position_sum: i64,
    positive: i64,
    neutral: i64,
    mixed: i64,
    negative: i64,
}

impl Counts {
    fn counts(&self) -> CompanyPeriod {
        CompanyPeriod {
            named: self.named,
            placed: self.placed,
            position_sum: self.position_sum,
            positive: self.positive,
            neutral: self.neutral,
            mixed: self.mixed,
            negative: self.negative,
            ..CompanyPeriod::default()
        }
    }
}
