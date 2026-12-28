// SPDX-License-Identifier: Apache-2.0
//! Starts, pauses, resumes and stops crawls.

use ever_pinler_crawler::{Frontier, Limits, Speed};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::ModuleContext;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{ActiveValue, Iterable, QueryOrder, QuerySelect, SqlErr};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use url::Url;
use utoipa::ToSchema;

use crate::round::{self, SiteFacts};
use crate::tables::crawl::{self, State};
use crate::tables::{idea, issue, link, page};

/// The most pages one crawl reads.
pub(crate) const MOST_PAGES: u32 = 10_000;
/// The most links from the start.
pub(crate) const DEEPEST: u16 = 50;
/// The most requests to one host at once.
pub(crate) const MOST_PARALLEL: u8 = 8;
/// The shortest pause between two requests to one host, in milliseconds.
pub(crate) const SHORTEST_PAUSE_MS: u32 = 100;
/// The most patterns to include, and the most to leave out.
pub(crate) const MOST_PATTERNS: usize = 20;
/// The longest pattern, in characters.
pub(crate) const LONGEST_PATTERN: usize = 200;
/// The states of a crawl that holds the one place of its workspace: it runs, or may run again. The table keeps one such
/// crawl a workspace, whatever starts at the same time.
pub(crate) const HOLDING: [State; 3] = [State::Running, State::Stopping, State::Paused];

/// How a person wants a site crawled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    /// The first address.
    #[schema(value_type = String, format = Uri)]
    pub(crate) start: Url,
    /// The most pages to read.
    pub(crate) most_pages: u32,
    /// The most links from the start.
    pub(crate) deepest: u16,
    /// Requests to one host at once.
    pub(crate) parallel: u8,
    /// The pause between two requests to one host, in milliseconds.
    pub(crate) pause_ms: u32,
    /// Only addresses that fit one of these patterns, `*` for any text and `$` for the end. Empty: every address.
    #[serde(default)]
    pub(crate) include: Vec<String>,
    /// No address that fits one of these patterns.
    #[serde(default)]
    pub(crate) exclude: Vec<String>,
    /// Whether the pages the sitemaps name are read too.
    pub(crate) reads_sitemaps: bool,
    /// Whether the other names below the host of the start belong to the site, such as `blog.` of the start's host.
    #[serde(default)]
    pub(crate) with_names_below: bool,
}

impl Plan {
    /// What is wrong with the plan, in a sentence for a person.
    pub(crate) fn problem(&self) -> Option<String> {
        if !matches!(self.start.scheme(), "http" | "https") || self.start.host_str().is_none() {
            return Some("The start must be an http or https address.".to_owned());
        }
        if !self.start.username().is_empty() || self.start.password().is_some() {
            return Some("The start must not hold a user name or a password.".to_owned());
        }
        if let Some(problem) = self.pattern_problem() {
            return Some(problem);
        }
        if !(1..=MOST_PAGES).contains(&self.most_pages) {
            return Some(format!(
                "Maximum pages must be an integer from 1 to {MOST_PAGES}."
            ));
        }
        if self.deepest > DEEPEST {
            return Some(format!("The depth must be at most {DEEPEST} links."));
        }
        if !(1..=MOST_PARALLEL).contains(&self.parallel) {
            return Some(format!(
                "Requests at once must be from 1 to {MOST_PARALLEL}."
            ));
        }
        if self.pause_ms < SHORTEST_PAUSE_MS {
            return Some(format!(
                "The pause must be at least {SHORTEST_PAUSE_MS} milliseconds."
            ));
        }
        None
    }

    fn pattern_problem(&self) -> Option<String> {
        let lists = [&self.include, &self.exclude];
        if lists.iter().any(|patterns| patterns.len() > MOST_PATTERNS) {
            return Some(format!(
                "A crawl takes at most {MOST_PATTERNS} patterns to include and {MOST_PATTERNS} to leave out."
            ));
        }
        let mut patterns = lists.into_iter().flatten();
        if patterns.any(|pattern| pattern.chars().count() > LONGEST_PATTERN) {
            return Some(format!(
                "A pattern is at most {LONGEST_PATTERN} characters long."
            ));
        }
        None
    }

    /// Whether two crawls read the same site: the same start, patterns and names below the host. Only such crawls
    /// are compared.
    pub(crate) fn is_comparable(&self, other: &Self) -> bool {
        self.start == other.start
            && self.include == other.include
            && self.exclude == other.exclude
            && self.with_names_below == other.with_names_below
    }

    pub(crate) fn limits(&self) -> Limits {
        Limits {
            most_pages: self.most_pages,
            deepest: self.deepest,
            follows_nofollow: false,
        }
    }

    pub(crate) fn speed(&self) -> Speed {
        Speed {
            parallel: self.parallel,
            pause_ms: self.pause_ms,
        }
    }
}

/// Why a crawl cannot start or change.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Refused {
    /// The plan is wrong.
    #[error("{0}")]
    Plan(String),
    /// Another crawl of the workspace runs, or is paused.
    #[error("Another crawl of this workspace is running or paused. Stop it first.")]
    Busy,
    /// No such crawl.
    #[error("Crawl not found.")]
    NotFound,
    /// The crawl is not in a state that allows the change.
    #[error("The crawl is {0} and cannot be changed this way.")]
    Wrong(&'static str),
    /// The database failed.
    #[error("{0}")]
    Database(#[from] DbErr),
}

impl From<JobError> for Refused {
    fn from(error: JobError) -> Self {
        Self::Database(DbErr::Custom(error.to_string()))
    }
}

/// One crawl of the workspace of the transaction.
pub(crate) async fn find(txn: &TenantTxn, id: Uuid) -> Result<Option<crawl::Model>, DbErr> {
    crawl::Entity::find()
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(crawl::Column::Id.eq(id))
        .one(txn.conn())
        .await
}

/// Takes the turn a round of the crawl began with, compared and set in one write: it is taken once, however often the
/// round runs. Gives the crawl as it is now, or None when another round took the turn or the crawl is over.
pub(crate) async fn take_turn(
    txn: &TenantTxn,
    crawl: &crawl::Model,
) -> Result<Option<crawl::Model>, DbErr> {
    let taken = crawl::Entity::update_many()
        .col_expr(crawl::Column::Turn, Expr::value(crawl.turn + 1))
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(crawl::Column::Id.eq(crawl.id))
        .filter(crawl::Column::Turn.eq(crawl.turn))
        .filter(crawl::Column::State.is_not_in([State::Done, State::Stopped, State::Failed]))
        .exec(txn.conn())
        .await?;
    if taken.rows_affected == 0 {
        return Ok(None);
    }
    find(txn, crawl.id).await
}

/// Crawls that ended before a crawl that are looked at to find the one to compare it with.
const LOOKED_BACK: u64 = 20;

/// The last crawl that ended before this one and read the same site the same way, to compare its issues with.
pub(crate) async fn before(
    txn: &TenantTxn,
    crawl: &crawl::Model,
) -> Result<Option<crawl::Model>, DbErr> {
    let Ok(plan) = serde_json::from_value::<Plan>(crawl.plan.clone()) else {
        return Ok(None);
    };
    let earlier = listed(txn, crawl.project_id)
        .filter(crawl::Column::State.is_in([State::Done, State::Stopped]))
        .filter(crawl::Column::Start.eq(crawl.start.clone()))
        .filter(crawl::Column::CreatedAt.lt(crawl.created_at))
        .limit(LOOKED_BACK)
        .all(txn.conn())
        .await?;
    let is_comparable = |row: &crawl::Model| {
        let other = serde_json::from_value::<Plan>(row.plan.clone());
        other.is_ok_and(|other| plan.is_comparable(&other))
    };
    Ok(earlier.into_iter().find(is_comparable))
}

/// Whether a crawl read every page it found.
pub(crate) fn is_complete(crawl: &crawl::Model) -> bool {
    crawl.state == State::Done && !crawl.is_cut
}

/// Writes a round: what is left to read, the facts of the site when the crawl began, and the pages it read.
pub(crate) async fn advance(
    txn: &TenantTxn,
    crawl: &crawl::Model,
    frontier: &Frontier,
    began: Option<&SiteFacts>,
    read: i32,
) -> Result<(), DbErr> {
    let (is_cut, waiting) = (frontier.is_cut(), small(frontier.left()));
    let frontier =
        serde_json::to_value(frontier).map_err(|error| DbErr::Custom(error.to_string()))?;
    let mut update = crawl::Entity::update_many()
        .col_expr(crawl::Column::Frontier, Expr::value(frontier))
        .col_expr(crawl::Column::IsCut, Expr::value(is_cut))
        .col_expr(crawl::Column::Waiting, Expr::value(waiting))
        .col_expr(
            crawl::Column::Pages,
            Expr::value(crawl.pages.saturating_add(read)),
        )
        .col_expr(crawl::Column::Turn, Expr::value(crawl.turn + 1));
    if let Some(began) = began {
        let site = serde_json::to_value(began).map_err(|error| DbErr::Custom(error.to_string()))?;
        update = update.col_expr(crawl::Column::Site, Expr::value(site));
    }
    update
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(crawl::Column::Id.eq(crawl.id))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// What a crawl found when it ended.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Ending {
    pub(crate) errors: i32,
    pub(crate) warnings: i32,
    pub(crate) notices: i32,
    pub(crate) health: Option<i32>,
}

fn small(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// No saved frontier: a crawl that is over keeps only whether it was cut and how much it left.
fn no_frontier() -> Expr {
    Expr::value(Option::<Json>::None)
}

/// Ends a crawl with its counts. What was left to read is let go.
pub(crate) async fn end(
    txn: &TenantTxn,
    crawl: &crawl::Model,
    state: State,
    ending: Ending,
    at: OffsetDateTime,
) -> Result<(), DbErr> {
    crawl::Entity::update_many()
        .col_expr(crawl::Column::State, Expr::value(state))
        .col_expr(crawl::Column::Errors, Expr::value(ending.errors))
        .col_expr(crawl::Column::Warnings, Expr::value(ending.warnings))
        .col_expr(crawl::Column::Notices, Expr::value(ending.notices))
        .col_expr(crawl::Column::Health, Expr::value(ending.health))
        .col_expr(crawl::Column::Turn, Expr::value(crawl.turn + 1))
        .col_expr(crawl::Column::Frontier, no_frontier())
        .col_expr(crawl::Column::EndedAt, Expr::value(Some(at)))
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(crawl::Column::Id.eq(crawl.id))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Ends a crawl that could not go on, with the reason for a person.
pub(crate) async fn fail(
    txn: &TenantTxn,
    id: Uuid,
    why: &str,
    at: OffsetDateTime,
) -> Result<(), DbErr> {
    crawl::Entity::update_many()
        .col_expr(crawl::Column::State, Expr::value(State::Failed))
        .col_expr(crawl::Column::Message, Expr::value(Some(why.to_owned())))
        .col_expr(crawl::Column::Frontier, no_frontier())
        .col_expr(crawl::Column::EndedAt, Expr::value(Some(at)))
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(crawl::Column::Id.eq(id))
        .filter(crawl::Column::State.is_not_in([State::Done, State::Stopped]))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Deletes a crawl with its pages, links, issues and ideas.
pub(crate) async fn delete(txn: &TenantTxn, id: Uuid) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    idea::Entity::delete_many()
        .filter(idea::Column::WorkspaceId.eq(workspace))
        .filter(idea::Column::CrawlId.eq(id))
        .exec(txn.conn())
        .await?;
    issue::Entity::delete_many()
        .filter(issue::Column::WorkspaceId.eq(workspace))
        .filter(issue::Column::CrawlId.eq(id))
        .exec(txn.conn())
        .await?;
    link::Entity::delete_many()
        .filter(link::Column::WorkspaceId.eq(workspace))
        .filter(link::Column::CrawlId.eq(id))
        .exec(txn.conn())
        .await?;
    page::Entity::delete_many()
        .filter(page::Column::WorkspaceId.eq(workspace))
        .filter(page::Column::CrawlId.eq(id))
        .exec(txn.conn())
        .await?;
    crawl::Entity::delete_many()
        .filter(crawl::Column::WorkspaceId.eq(workspace))
        .filter(crawl::Column::Id.eq(id))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The crawls of the workspace, newest first, without what is left to read and the facts of the site: a list never
/// carries the large columns. A caller adds its filters and its page.
pub(crate) fn listed(txn: &TenantTxn, project: Option<Uuid>) -> Select<crawl::Entity> {
    let light = crawl::Column::iter()
        .filter(|column| !matches!(column, crawl::Column::Frontier | crawl::Column::Site));
    let mut query = crawl::Entity::find()
        .select_only()
        .columns(light)
        .expr_as(Expr::value(Option::<Json>::None), "frontier")
        .expr_as(Expr::value(Option::<Json>::None), "site")
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .order_by_desc(crawl::Column::CreatedAt)
        .order_by_desc(crawl::Column::Id);
    if let Some(project) = project {
        query = query.filter(crawl::Column::ProjectId.eq(project));
    }
    query
}

/// Starts a crawl and queues its first round.
pub(crate) async fn start(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Option<Uuid>,
    plan: &Plan,
) -> Result<crawl::Model, Refused> {
    if let Some(problem) = plan.problem() {
        return Err(Refused::Plan(problem));
    }
    let holding = crawl::Entity::find()
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(crawl::Column::State.is_in(HOLDING))
        .count(txn.conn())
        .await?;
    if holding > 0 {
        return Err(Refused::Busy);
    }
    let id = cx.ids().next();
    let row = crawl::ActiveModel {
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        id: ActiveValue::Set(id),
        project_id: ActiveValue::Set(project),
        start: ActiveValue::Set(plan.start.to_string()),
        state: ActiveValue::Set(State::Running),
        plan: ActiveValue::Set(
            serde_json::to_value(plan).map_err(|error| DbErr::Custom(error.to_string()))?,
        ),
        frontier: ActiveValue::Set(None),
        is_cut: ActiveValue::Set(false),
        waiting: ActiveValue::Set(0),
        site: ActiveValue::Set(None),
        pages: ActiveValue::Set(0),
        turn: ActiveValue::Set(0),
        errors: ActiveValue::Set(0),
        warnings: ActiveValue::Set(0),
        notices: ActiveValue::Set(0),
        health: ActiveValue::Set(None),
        message: ActiveValue::Set(None),
        created_at: ActiveValue::Set(cx.now()),
        ended_at: ActiveValue::Set(None),
    };
    let row = match row.insert(txn.conn()).await {
        Ok(row) => row,
        Err(error) if is_taken(&error) => return Err(Refused::Busy),
        Err(error) => return Err(error.into()),
    };
    round::queue(cx, txn, id, 0).await?;
    Ok(row)
}

/// Whether another crawl took the place of the workspace while this one started.
fn is_taken(error: &DbErr) -> bool {
    matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_)))
}

/// Pauses a running crawl. The round that runs ends, and no other starts.
pub(crate) async fn pause(txn: &TenantTxn, id: Uuid) -> Result<crawl::Model, Refused> {
    change(txn, id, &[State::Running], State::Paused).await
}

/// Goes on with a paused crawl. It held the place of its workspace while it was paused.
pub(crate) async fn resume(
    cx: &ModuleContext,
    txn: &TenantTxn,
    id: Uuid,
) -> Result<crawl::Model, Refused> {
    let row = change(txn, id, &[State::Paused], State::Running).await?;
    round::queue(cx, txn, id, row.turn).await?;
    Ok(row)
}

/// Stops a crawl. Its issues are found for the pages it read.
pub(crate) async fn stop(
    cx: &ModuleContext,
    txn: &TenantTxn,
    id: Uuid,
) -> Result<crawl::Model, Refused> {
    let row = change(txn, id, &[State::Running, State::Paused], State::Stopping).await?;
    round::queue(cx, txn, id, row.turn).await?;
    Ok(row)
}

async fn change(
    txn: &TenantTxn,
    id: Uuid,
    from: &[State],
    to: State,
) -> Result<crawl::Model, Refused> {
    let changed = crawl::Entity::update_many()
        .col_expr(crawl::Column::State, Expr::value(to))
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(crawl::Column::Id.eq(id))
        .filter(crawl::Column::State.is_in(from.iter().copied()))
        .exec(txn.conn())
        .await?;
    let row = find(txn, id).await?.ok_or(Refused::NotFound)?;
    if changed.rows_affected == 0 {
        return Err(Refused::Wrong(state_name(row.state)));
    }
    Ok(row)
}

pub(crate) fn state_name(state: State) -> &'static str {
    match state {
        State::Running => "running",
        State::Paused => "paused",
        State::Stopping => "stopping",
        State::Done => "done",
        State::Stopped => "stopped",
        State::Failed => "failed",
    }
}
