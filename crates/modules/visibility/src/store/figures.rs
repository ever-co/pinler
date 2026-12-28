// SPDX-License-Identifier: Apache-2.0
//! The counts of the days for a filter, summed over a period. The figures read only the tables of days and weeks, so they
//! stay when the answers are removed.

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, Func, IntoColumnRef, Query, SelectStatement, SimpleExpr};
use sea_orm::{Condition, FromQueryResult};

use crate::domain::days::Pair;
use crate::domain::figures::{CompanyPeriod, PairPeriod, Period, Read};
pub(crate) use crate::domain::trend::Days;
use crate::store::counted::{Counted, PAIR, Table};
use crate::tables::answers::answer;
use crate::tables::days::{day_domain, day_pair, day_search};
use crate::tables::setup::{engine, prompt, prompt_tag};

/// Which answers the figures are made of. An empty list or nothing given leaves all in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Filter {
    /// The routes of engines, as their plugins name them.
    pub(crate) engines: Vec<String>,
    pub(crate) countries: Vec<String>,
    pub(crate) prompts: Vec<Uuid>,
    pub(crate) personas: Vec<Uuid>,
    pub(crate) tags: Vec<String>,
    pub(crate) intents: Vec<String>,
    pub(crate) branded: Option<bool>,
}

/// The columns the day tables have in common, for one filter to hold for each. The workspace is named here and not left to
/// the row policy alone, which Postgres asks for every row.
macro_rules! of_filter {
    ($table:ident, $workspace:expr, $project:expr, $days:expr, $filter:expr) => {{
        let (workspace, project) = ($workspace, $project);
        let mut wanted = Condition::all()
            .add($table::Column::WorkspaceId.eq(workspace))
            .add($table::Column::ProjectId.eq(project))
            .add($table::Column::Day.gte($days.from))
            .add($table::Column::Day.lte($days.to));
        if !$filter.engines.is_empty() {
            let engines = $filter.routes(workspace, project);
            wanted = wanted.add($table::Column::EngineId.in_subquery(engines));
        }
        if !$filter.countries.is_empty() {
            wanted = wanted.add($table::Column::Country.is_in($filter.countries.iter().cloned()));
        }
        if $filter.asks_prompts() {
            let prompts = $filter.wanted(workspace, project);
            wanted = wanted.add($table::Column::PromptId.in_subquery(prompts));
        }
        wanted
    }};
}

impl Filter {
    /// Whether the filter looks at the prompts themselves.
    pub(crate) const fn asks_prompts(&self) -> bool {
        !(self.prompts.is_empty()
            && self.personas.is_empty()
            && self.tags.is_empty()
            && self.intents.is_empty()
            && self.branded.is_none())
    }

    /// The day counts of cited domains it leaves in.
    pub(crate) fn of_domains(&self, workspace: Uuid, project: Uuid, days: Days) -> Condition {
        of_filter!(day_domain, workspace, project, days, self)
    }

    /// The day counts of pairs it leaves in.
    pub(crate) fn of_pairs(&self, workspace: Uuid, project: Uuid, days: Days) -> Condition {
        of_filter!(day_pair, workspace, project, days, self)
    }

    /// The day counts of searches it leaves in.
    pub(crate) fn of_searches(&self, workspace: Uuid, project: Uuid, days: Days) -> Condition {
        of_filter!(day_search, workspace, project, days, self)
    }

    /// The answers it leaves in.
    pub(crate) fn of_answers(&self, workspace: Uuid, project: Uuid) -> Condition {
        let mut wanted = Condition::all().add(answer::Column::WorkspaceId.eq(workspace));
        if !self.engines.is_empty() {
            wanted =
                wanted.add(answer::Column::EngineId.in_subquery(self.routes(workspace, project)));
        }
        if !self.countries.is_empty() {
            wanted = wanted.add(answer::Column::Country.is_in(self.countries.iter().cloned()));
        }
        if self.asks_prompts() {
            wanted =
                wanted.add(answer::Column::PromptId.in_subquery(self.wanted(workspace, project)));
        }
        wanted
    }

    /// The engines it leaves in.
    pub(crate) fn routes(&self, workspace: Uuid, project: Uuid) -> SelectStatement {
        Query::select()
            .column(engine::Column::Id)
            .from(engine::Entity)
            .and_where(engine::Column::WorkspaceId.eq(workspace))
            .and_where(engine::Column::ProjectId.eq(project))
            .and_where(engine::Column::EngineKey.is_in(self.engines.iter().cloned()))
            .to_owned()
    }

    /// The prompts it leaves in. A variant or a translation goes with the prompt it was made of.
    pub(crate) fn wanted(&self, workspace: Uuid, project: Uuid) -> SelectStatement {
        let mut wanted = Query::select();
        wanted
            .column(prompt::Column::Id)
            .from(prompt::Entity)
            .and_where(prompt::Column::WorkspaceId.eq(workspace))
            .and_where(prompt::Column::ProjectId.eq(project));
        if !self.prompts.is_empty() {
            let itself = Condition::any()
                .add(prompt::Column::Id.is_in(self.prompts.iter().copied()))
                .add(prompt::Column::ParentId.is_in(self.prompts.iter().copied()));
            wanted.cond_where(itself);
        }
        if !self.personas.is_empty() {
            wanted.and_where(prompt::Column::PersonaId.is_in(self.personas.iter().copied()));
        }
        if !self.intents.is_empty() {
            wanted.and_where(prompt::Column::Intent.is_in(self.intents.iter().cloned()));
        }
        if let Some(branded) = self.branded {
            wanted.and_where(prompt::Column::Branded.eq(branded));
        }
        if !self.tags.is_empty() {
            let tagged = Query::select()
                .column(prompt_tag::Column::PromptId)
                .from(prompt_tag::Entity)
                .and_where(prompt_tag::Column::WorkspaceId.eq(workspace))
                .and_where(prompt_tag::Column::ProjectId.eq(project))
                .and_where(prompt_tag::Column::Tag.is_in(self.tags.iter().cloned()))
                .to_owned();
            wanted.and_where(prompt::Column::Id.in_subquery(tagged));
        }
        wanted
    }
}

pub(crate) fn sum(column: impl IntoColumnRef) -> SimpleExpr {
    Func::cast_as(Func::sum(Expr::col(column)), Alias::new("bigint")).into()
}

#[derive(FromQueryResult)]
struct PairSum {
    prompt_id: Uuid,
    engine_id: Uuid,
    country: String,
    planned: i64,
    answered: i64,
}

#[derive(FromQueryResult)]
struct ReadSum {
    prompt_id: Uuid,
    engine_id: Uuid,
    country: String,
    companies: Vec<Uuid>,
    answers: i64,
}

#[derive(FromQueryResult)]
struct CompanySum {
    prompt_id: Uuid,
    engine_id: Uuid,
    country: String,
    company_id: Uuid,
    named: i64,
    recommended: i64,
    knows_nothing: i64,
    position_sum: i64,
    placed: i64,
    position_squares: i64,
    first_places: i64,
    positive: i64,
    neutral: i64,
    mixed: i64,
    negative: i64,
}

/// The counts of a filter over the days of a period.
pub(crate) async fn period(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<Period, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    sums(txn, &Counted::of(workspace, project, filter, days)).await
}

/// These counts by pair.
pub(crate) async fn sums(txn: &TenantTxn, counted: &Counted<'_>) -> Result<Period, DbErr> {
    let mut period = planned(txn, counted).await?;
    add_reads(txn, counted, &mut period).await?;
    add_companies(txn, counted, &mut period).await?;
    Ok(period)
}

/// A table added up by pair.
fn by_pair(counted: &Counted<'_>, table: Table) -> SelectStatement {
    let counts = || table.counts().iter().map(|(name, _)| *name);
    let columns: Vec<&str> = table.of().into_iter().chain(counts()).collect();
    let mut sums = Query::select();
    sums.from_subquery(counted.rows(table, &columns), "rows")
        .columns(PAIR)
        .group_by_columns(PAIR);
    if let Some(of) = table.of() {
        sums.column(of).group_by_col(of);
    }
    for name in counts() {
        sums.expr_as(sum(name), name);
    }
    sums
}

/// The pairs that were asked in the period, with the questions planned and answered.
async fn planned(txn: &TenantTxn, counted: &Counted<'_>) -> Result<Period, DbErr> {
    let mut period = Period::default();
    let pairs = by_pair(counted, Table::Pairs);
    for row in txn.conn().query_all(&pairs).await? {
        let row = PairSum::from_query_result(&row, "")?;
        let pair = Pair {
            prompt: row.prompt_id,
            engine: row.engine_id,
            country: row.country,
        };
        let counts = PairPeriod {
            planned: row.planned,
            answered: row.answered,
            ..PairPeriod::default()
        };
        period.insert(pair, counts);
    }
    Ok(period)
}

/// Puts the answers read, by list of companies, on the pairs of the period.
async fn add_reads(
    txn: &TenantTxn,
    counted: &Counted<'_>,
    period: &mut Period,
) -> Result<(), DbErr> {
    let mut lists: BTreeSet<Arc<[Uuid]>> = BTreeSet::new();
    let reads = by_pair(counted, Table::Reads);
    for row in txn.conn().query_all(&reads).await? {
        let row = ReadSum::from_query_result(&row, "")?;
        let pair = Pair {
            prompt: row.prompt_id,
            engine: row.engine_id,
            country: row.country,
        };
        let companies = lists.get(&row.companies[..]).cloned();
        let companies = companies.unwrap_or_else(|| {
            let list: Arc<[Uuid]> = row.companies.into();
            lists.insert(list.clone());
            list
        });
        if let Some(found) = period.get_mut(&pair) {
            let answers = row.answers;
            found.reads.push(Read { answers, companies });
        }
    }
    Ok(())
}

/// Puts the counts of every company on the pairs of the period.
async fn add_companies(
    txn: &TenantTxn,
    counted: &Counted<'_>,
    period: &mut Period,
) -> Result<(), DbErr> {
    let companies = by_pair(counted, Table::Told);
    for row in txn.conn().query_all(&companies).await? {
        let row = CompanySum::from_query_result(&row, "")?;
        let pair = Pair {
            prompt: row.prompt_id,
            engine: row.engine_id,
            country: row.country,
        };
        let counts = CompanyPeriod {
            named: row.named,
            recommended: row.recommended,
            knows_nothing: row.knows_nothing,
            position_sum: row.position_sum,
            placed: row.placed,
            position_squares: row.position_squares,
            first_places: row.first_places,
            positive: row.positive,
            neutral: row.neutral,
            mixed: row.mixed,
            negative: row.negative,
        };
        if let Some(found) = period.get_mut(&pair) {
            found.companies.insert(row.company_id, counts);
        }
    }
    Ok(())
}
