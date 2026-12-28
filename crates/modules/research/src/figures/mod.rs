// SPDX-License-Identifier: Apache-2.0
//! What the runs of a project add up to: how often its answers name the brand and cite the site, which hosts they cite,
//! where its keywords stand, and what an index of links says of its site.
//!
//! A completed run is turned into typed rows once, by rules that need no database, so a figure counts rows and never
//! reads an answer. The findings of the run stay the source: when a rule changes, [`RULES`] is raised, and the rows of
//! each run are made again when a figure next asks for them. That also makes the rows of runs from before.

mod answers;
mod authority;
pub(crate) mod cohorts;
mod order;
mod overview;
pub(crate) mod questions;
mod ranks;
#[cfg(test)]
pub(crate) mod tests;
mod view;
pub(crate) mod written;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, ExprTrait as _, SimpleExpr};
use sea_orm::{
    ActiveModelTrait, ColumnTrait as _, EntityTrait, QueryFilter as _, QueryOrder as _,
    QuerySelect as _,
};
use uuid::Uuid;

use questions::Citation;

use crate::tables::run::{self, Status};
use crate::tables::{answer, answer_source, authority_reading, citation, rank_point};

pub(crate) use answers::{Answer, answers_of};
pub(crate) use overview::{Window, first_answers, first_readings, first_readings_of, read};
pub(crate) use questions::sha256_of;
pub(crate) use view::{CoverageView, DashboardView, DateSource, RankEvidenceView, RankView};

/// The version of the rules the rows are made with.
const RULES: i32 = 2;
/// How many runs are turned into rows at a time.
const BATCH: u64 = 100;
/// How many rows go into one statement, so it stays under the number of values a statement can hold.
const ROWS: usize = 1_000;

/// The project whose runs become rows. Its domain says which pages are its own, and never changes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Of<'a> {
    pub(crate) project: Uuid,
    pub(crate) domain: &'a str,
}

/// Makes the rows of the completed runs of a project that have none by these rules.
pub(crate) async fn catch_up(cx: &ModuleContext, txn: &TenantTxn, of: Of<'_>) -> Result<(), DbErr> {
    loop {
        // In one order, so two readers wait for each other and never each for the other.
        let runs = run::Entity::find()
            .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(run::Column::ProjectId.eq(of.project))
            .filter(run::Column::Figures.lt(RULES))
            .filter(run::Column::Status.eq(Status::Completed))
            .order_by_asc(run::Column::CreatedAt)
            .order_by_asc(run::Column::Id)
            .limit(BATCH)
            .all(txn.conn())
            .await?;
        if runs.is_empty() {
            return Ok(());
        }
        keep(cx, txn, of.domain, &runs).await?;
    }
}

/// Which of these projects have completed runs without rows by these rules.
pub(crate) async fn behind(txn: &TenantTxn, projects: &[Uuid]) -> Result<Vec<Uuid>, DbErr> {
    run::Entity::find()
        .select_only()
        .column(run::Column::ProjectId)
        .distinct()
        .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(run::Column::ProjectId.is_in(projects.iter().copied()))
        .filter(run::Column::Figures.lt(RULES))
        .filter(run::Column::Status.eq(Status::Completed))
        .into_tuple()
        .all(txn.conn())
        .await
}

/// Keeps the rows of completed runs of a project on this domain, once for each version of the rules.
pub(crate) async fn keep(
    cx: &ModuleContext,
    txn: &TenantTxn,
    domain: &str,
    runs: &[run::Model],
) -> Result<(), DbErr> {
    let mut rows = Rows::default();
    let mut taken = Vec::new();
    let mut unplaced = Vec::new();
    for run in runs {
        if !take(txn, run.id).await? {
            continue;
        }
        taken.push(run.id);
        let has_answers = rows.add(cx, run, domain);
        if has_answers && run.answers_order.is_none() {
            unplaced.push(run);
        }
    }
    remove(txn, &taken).await?;
    rows.insert(txn).await?;
    order::place(txn, &unplaced).await
}

/// Marks a run as having rows by these rules, or says that another reader made them meanwhile.
async fn take(txn: &TenantTxn, run: Uuid) -> Result<bool, DbErr> {
    let marked = run::Entity::update_many()
        .col_expr(run::Column::Figures, Expr::value(RULES))
        .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(run::Column::Id.eq(run))
        .filter(run::Column::Figures.lt(RULES))
        .exec(txn.conn())
        .await?;
    Ok(marked.rows_affected == 1)
}

/// Removes the rows older rules made of these runs.
async fn remove(txn: &TenantTxn, runs: &[Uuid]) -> Result<(), DbErr> {
    let conn = txn.conn();
    let workspace = txn.scope().workspace().uuid();
    let of_runs =
        |own: SimpleExpr, run: SimpleExpr| own.eq(workspace).and(run.is_in(runs.iter().copied()));
    let sources = answer_source::Entity::delete_many();
    let sources = sources.filter(of_runs(
        answer_source::Column::WorkspaceId.into_expr(),
        answer_source::Column::RunId.into_expr(),
    ));
    sources.exec(conn).await?;
    let citations = citation::Entity::delete_many();
    let citations = citations.filter(of_runs(
        citation::Column::WorkspaceId.into_expr(),
        citation::Column::RunId.into_expr(),
    ));
    citations.exec(conn).await?;
    let answers = answer::Entity::delete_many();
    let answers = answers.filter(of_runs(
        answer::Column::WorkspaceId.into_expr(),
        answer::Column::RunId.into_expr(),
    ));
    answers.exec(conn).await?;
    let points = rank_point::Entity::delete_many();
    let points = points.filter(of_runs(
        rank_point::Column::WorkspaceId.into_expr(),
        rank_point::Column::RunId.into_expr(),
    ));
    points.exec(conn).await?;
    let readings = authority_reading::Entity::delete_many();
    let readings = readings.filter(of_runs(
        authority_reading::Column::WorkspaceId.into_expr(),
        authority_reading::Column::RunId.into_expr(),
    ));
    readings.exec(conn).await.map(drop)
}

/// The rows of some runs, before they are stored.
#[derive(Default)]
struct Rows {
    answers: Vec<answer::ActiveModel>,
    sources: Vec<answer_source::ActiveModel>,
    citations: Vec<citation::ActiveModel>,
    points: Vec<rank_point::ActiveModel>,
    readings: Vec<authority_reading::ActiveModel>,
}

impl Rows {
    /// Adds the rows of a run and says whether it holds an answer.
    fn add(&mut self, cx: &ModuleContext, run: &run::Model, domain: &str) -> bool {
        let answers = answers::answers_of(run, domain);
        let has_answers = !answers.is_empty();
        for answer in answers {
            self.add_answer(cx, run, answer);
        }
        let points = ranks::ranks_of(run).into_iter();
        self.points
            .extend(points.map(|point| rank_point::ActiveModel {
                workspace_id: Set(run.workspace_id),
                id: Set(cx.ids().next()),
                project_id: Set(run.project_id),
                run_id: Set(run.id),
                run_created_at: Set(run.created_at),
                position: Set(point.position),
                provider_id: Set(run.provider_id.clone()),
                series: Set(run.series.clone()),
                keyword: Set(point.keyword),
                rank: Set(point.rank),
                standing: Set(point.standing),
                returned: Set(point.returned),
                captured_at: Set(point.captured_at),
                measured_at: Set(point.captured_at.unwrap_or(run.created_at)),
                capture_key: Set(point.capture_key),
            }));
        let readings = authority::readings_of(run).into_iter();
        let readings = readings.map(|reading| authority_reading::ActiveModel {
            workspace_id: Set(run.workspace_id),
            id: Set(cx.ids().next()),
            project_id: Set(run.project_id),
            run_id: Set(run.id),
            provider_id: Set(run.provider_id.clone()),
            site: Set(reading.site),
            measured_at: Set(run.completed_at.unwrap_or(run.created_at)),
            rank: Set(reading.rank),
            scale_low: Set(reading.scale.map(|(lowest, _)| lowest)),
            scale_high: Set(reading.scale.map(|(_, highest)| highest)),
            referring_domains: Set(reading.referring_domains),
        });
        self.readings.extend(readings);
        has_answers
    }

    fn add_answer(&mut self, cx: &ModuleContext, run: &run::Model, answer: Answer) {
        let id = cx.ids().next();
        let links = answer.hosts.into_iter();
        self.sources
            .extend(links.map(|host| answer_source::ActiveModel {
                workspace_id: Set(run.workspace_id),
                id: Set(cx.ids().next()),
                project_id: Set(run.project_id),
                run_id: Set(run.id),
                answer_id: Set(id),
                host: Set(host),
            }));
        let question = answer.question;
        let (engine, key) = question.as_ref().map_or((None, None), |question| {
            (question.engine.clone(), Some(question.key.clone()))
        });
        let sources = question.map(|question| question.sources);
        let competing = sources
            .as_ref()
            .and_then(|sources| sources.competing.clone());
        let (competing_position, competing_host) = competing.unzip();
        let (bucket, coverage) = sources.as_ref().map_or((None, None), |sources| {
            (Some(questions::name_of(sources.bucket)), sources.coverage)
        });
        self.add_citations(
            cx,
            run,
            id,
            sources.map_or_default(|sources| sources.citations),
        );
        self.answers.push(answer::ActiveModel {
            workspace_id: Set(run.workspace_id),
            id: Set(id),
            project_id: Set(run.project_id),
            run_id: Set(run.id),
            run_created_at: Set(run.created_at),
            position: Set(answer.position),
            provider_id: Set(run.provider_id.clone()),
            series: Set(run.series.clone()),
            returned: Set(answer.returned),
            prompt: Set(answer.asked.prompt),
            engine: Set(answer.asked.engine),
            method: Set(answer.asked.method),
            answered_by: Set(answer.asked.model),
            market: Set(answer.asked.market),
            language: Set(answer.asked.language),
            captured_at: Set(answer.captured_at),
            measured_at: Set(answer.captured_at.unwrap_or(run.created_at)),
            mentioned: Set(answer.mentioned),
            cited: Set(answer.cited),
            capture_key: Set(answer.capture_key),
            question_engine: Set(engine),
            question_key: Set(key),
            bucket: Set(bucket.map(str::to_owned)),
            coverage_position: Set(coverage),
            competing_position: Set(competing_position),
            competing_host: Set(competing_host),
        });
    }

    fn add_citations(
        &mut self,
        cx: &ModuleContext,
        run: &run::Model,
        answer: Uuid,
        cited: Vec<Citation>,
    ) {
        let rows = cited.into_iter().map(|cited| citation::ActiveModel {
            workspace_id: Set(run.workspace_id),
            id: Set(cx.ids().next()),
            project_id: Set(run.project_id),
            run_id: Set(run.id),
            answer_id: Set(answer),
            position: Set(cited.position),
            page_url: Set(cited.page),
            page_key: Set(cited.page_key),
            title: Set(cited.title),
            site: Set(cited.site),
            relationship: Set(cited.relationship),
            matched_domain: Set(cited.matched),
        });
        self.citations.extend(rows);
    }

    async fn insert(self, txn: &TenantTxn) -> Result<(), DbErr> {
        insert(txn, self.answers).await?;
        insert(txn, self.sources).await?;
        insert(txn, self.citations).await?;
        insert(txn, self.points).await?;
        insert(txn, self.readings).await
    }
}

async fn insert<A>(txn: &TenantTxn, rows: Vec<A>) -> Result<(), DbErr>
where
    A: ActiveModelTrait + Clone,
{
    for batch in rows.chunks(ROWS) {
        let insert = <A::Entity as EntityTrait>::insert_many(batch.to_vec());
        insert.exec_without_returning(txn.conn()).await?;
    }
    Ok(())
}
