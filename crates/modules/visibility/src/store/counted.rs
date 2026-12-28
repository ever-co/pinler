// SPDX-License-Identifier: Apache-2.0
//! The counts of a period for a filter, as rows. A year of a large project is more than a million rows of days, so a long
//! period is read from its whole weeks and from the days that are left at its two ends. A row of a week counts exactly
//! what its days count together, so what is added up from the rows is the same either way.

use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::extension::postgres::PgFunc;
use sea_orm::sea_query::{
    Alias, Expr, ExprTrait as _, PgDateTruncUnit, Query, SelectStatement, SimpleExpr, UnionType,
};

use crate::domain::trend::{Days, Part, Step};
use crate::store::figures::Filter;

/// The columns that name a pair.
pub(crate) const PAIR: [&str; 3] = ["prompt_id", "engine_id", "country"];

/// What a count of a table is stored as.
const SMALL: &str = "integer";
const LARGE: &str = "bigint";

/// The tables the figures are made of. Each has a row a day of a pair, and a sister with a row a week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Table {
    /// The questions planned and answered, and the answers that were read.
    Pairs,
    /// The answers that were read, and for which companies.
    Reads,
    /// What they say of each company.
    Told,
}

impl Table {
    pub(crate) const fn name(self, step: Step) -> &'static str {
        match (self, step) {
            (Self::Pairs, Step::Day) => "visibility_day_pairs",
            (Self::Pairs, Step::Week) => "visibility_week_pairs",
            (Self::Reads, Step::Day) => "visibility_day_reads",
            (Self::Reads, Step::Week) => "visibility_week_reads",
            (Self::Told, Step::Day) => "visibility_day_companies",
            (Self::Told, Step::Week) => "visibility_week_companies",
        }
    }

    /// What it has a row of for each pair.
    pub(crate) const fn of(self) -> Option<&'static str> {
        match self {
            Self::Pairs => None,
            Self::Reads => Some("companies"),
            Self::Told => Some("company_id"),
        }
    }

    /// The columns that are added up, and what each is stored as.
    pub(crate) const fn counts(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Pairs => &[("planned", SMALL), ("answered", SMALL), ("read", SMALL)],
            Self::Reads => &[("answers", SMALL)],
            Self::Told => &[
                ("named", SMALL),
                ("recommended", SMALL),
                ("knows_nothing", SMALL),
                ("placed", SMALL),
                ("position_sum", LARGE),
                ("position_squares", LARGE),
                ("first_places", SMALL),
                ("positive", SMALL),
                ("neutral", SMALL),
                ("mixed", SMALL),
                ("negative", SMALL),
            ],
        }
    }
}

/// The Monday of the week of a day.
pub(crate) fn monday(day: Expr) -> SimpleExpr {
    let day = day.cast_as(Alias::new("timestamp"));
    let week = Expr::from(PgFunc::date_trunc(PgDateTruncUnit::Week, day));
    week.cast_as(Alias::new("date"))
}

/// The counts of a period.
pub(crate) struct Counted<'a> {
    workspace: Uuid,
    project: Uuid,
    filter: &'a Filter,
    parts: Vec<Part>,
}

impl<'a> Counted<'a> {
    pub(crate) fn of(workspace: Uuid, project: Uuid, filter: &'a Filter, days: Days) -> Self {
        Self {
            workspace,
            project,
            filter,
            parts: days.parts(),
        }
    }

    /// The same read from its days alone.
    pub(crate) fn by_day(workspace: Uuid, project: Uuid, filter: &'a Filter, days: Days) -> Self {
        let step = Step::Day;
        Self {
            workspace,
            project,
            filter,
            parts: vec![Part { step, days }],
        }
    }

    /// The same with these days before them, which stay days.
    pub(crate) fn after(mut self, days: Days) -> Self {
        let step = Step::Day;
        self.parts.push(Part { step, days });
        self
    }

    /// The rows of a table with these columns, and `day`: the day of each, or the Monday of its week.
    pub(crate) fn rows(&self, table: Table, columns: &[&'static str]) -> SelectStatement {
        self.each(|part| {
            let mut rows = self.part(table, part);
            rows.expr_as(Expr::col(begin(part.step)), "day")
                .columns(PAIR)
                .columns(columns.iter().copied());
            rows
        })
    }

    /// The days of each pair with answers that were read, with how many. A week stands on the last of them, with all its
    /// answers as `read` and with those of that day as `last`.
    pub(crate) fn read(&self) -> SelectStatement {
        self.each(|part| {
            let (day, last) = match part.step {
                Step::Day => ("day", "read"),
                Step::Week => ("last_day", "last_read"),
            };
            let mut rows = self.part(Table::Pairs, part);
            rows.columns(PAIR)
                .expr_as(Expr::col(day), "day")
                .column("read")
                .expr_as(Expr::col(last), "last")
                .and_where(Expr::col("read").gt(0));
            rows
        })
    }

    /// The rows of every part, one after the other.
    fn each(&self, rows: impl Fn(&Part) -> SelectStatement) -> SelectStatement {
        let mut parts = self.parts.iter().map(rows);
        let mut all = parts.next().unwrap_or_default();
        for part in parts {
            all.union(UnionType::All, part);
        }
        all
    }

    fn part(&self, table: Table, part: &Part) -> SelectStatement {
        let name = table.name(part.step);
        let of = |column: &'static str| Expr::col((name, column));
        let begin = begin(part.step);
        // The workspace is named here and not left to the row policy alone, which Postgres asks for every row.
        let mut wanted = Condition::all()
            .add(of("workspace_id").eq(self.workspace))
            .add(of("project_id").eq(self.project))
            .add(of(begin).gte(part.days.from))
            .add(of(begin).lte(part.days.to));
        if !self.filter.engines.is_empty() {
            let engines = self.filter.routes(self.workspace, self.project);
            wanted = wanted.add(of("engine_id").in_subquery(engines));
        }
        if !self.filter.countries.is_empty() {
            wanted = wanted.add(of("country").is_in(self.filter.countries.iter().cloned()));
        }
        if self.filter.asks_prompts() {
            let prompts = self.filter.wanted(self.workspace, self.project);
            wanted = wanted.add(of("prompt_id").in_subquery(prompts));
        }
        Query::select().from(name).cond_where(wanted).to_owned()
    }
}

/// The column that says which day or week a row is of.
const fn begin(step: Step) -> &'static str {
    match step {
        Step::Day => "day",
        Step::Week => "week",
    }
}
