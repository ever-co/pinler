// SPDX-License-Identifier: Apache-2.0
//! The page that carries a mention, read when the person asks and once a day by Pinler, so a page that adds or drops the
//! product is seen without anyone asking.
//!
//! Each agreed or live thread with a page has a chain of jobs. A job reads the page once it is due, then queues the next
//! one for when the page is due again. The key of a job holds the moment it is due, so two changes that queue the same
//! read queue it once. The chains end when the module stays off for a week, and begin again when it is switched on.

use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_destinations::listing;
use ever_pinler_http::ApiResult;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_module_api::{ModuleContext, Resume};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{Research, RunId};
use ever_pinler_submissions_api::Submissions;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::threads::kinds::ThreadState;
use crate::domain::threads::notices::{Seen, mention_live, mention_removed};
use crate::domain::threads::placement::{Placement, check_delay, placement};
use crate::neighbours::optional;
use crate::tables::kinds::PageState;
use crate::tables::thread;
use crate::{page_reader, threads};

const LOOK: JobKind = JobKind::from_static("check-placement");
/// How many hours pass between two reads of a page, unless the operator sets another number.
pub(crate) const CHECK_HOURS: &str = "PINLER_PLACEMENT_CHECK_HOURS";
/// What the log says when a read fails, as before.
pub(crate) const NOT_CHECKED: &str =
    "A mention page could not be checked. It is checked again tomorrow.";
/// One turn reads one page.
const LONGEST: Duration = Duration::from_secs(120);

/// The kind of job, for the module.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(LOOK, CheckPlacement).limit(LONGEST)
}

/// Who asked for a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asks {
    /// The person, who sees the answer.
    Person,
    /// The daily round. Nobody is looking at the thread, so what changed can raise an alert.
    Round,
}

/// What a read found: the page, and where it leaves the thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Look {
    url: String,
    result: Placement,
}

/// Whether Pinler reads the page of a thread by itself.
fn is_followed(row: &thread::Model) -> bool {
    let is_there = matches!(row.state, ThreadState::Agreed | ThreadState::Live);
    is_there && row.placement_url.is_some()
}

/// When the page is due: so long after it last had its turn or was read. One that never was waits as long after the
/// thread changed, since the person looks at it then.
fn due(row: &thread::Model, every: time::Duration) -> OffsetDateTime {
    let last = Ord::max(row.placement_round_at, row.placement_checked_at);
    last.unwrap_or(row.updated_at).saturating_add(every)
}

fn delay(cx: &ModuleContext) -> time::Duration {
    check_delay(cx.env().get(CHECK_HOURS))
}

/// Queues the next read of a page inside the transaction that wrote its thread, if Pinler follows it.
pub(crate) async fn follow_later(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &thread::Model,
) -> Result<(), DbErr> {
    if !is_followed(row) {
        return Ok(());
    }
    let at = due(row, delay(cx));
    let key = format!("{}:{}", row.id, at.unix_timestamp());
    let job = NewJob::about(LOOK, row.id).key(key).at(at);
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// Reads the page of a thread once, on its own site. A project without a product profile has nothing to look for.
pub(crate) async fn look(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    row: &thread::Model,
) -> ApiResult<Look> {
    let project = ProjectId::from(row.project_id);
    let submissions = cx.service::<dyn Submissions>(scope).await?;
    let product = submissions.listing_terms(call, project).await??;
    let url = row.placement_url.clone().unwrap_or_default();
    let page = page_reader::read(&cx.outbound_for(scope), &url).await;
    let names_product = page.state == PageState::Found
        && listing::read_page(&page.source, None, &product.terms, &[]).mentions;
    let state = match page.state {
        PageState::Found => listing::PageState::Found,
        PageState::Gone => listing::PageState::Gone,
        PageState::Unreadable => listing::PageState::Unreadable,
    };
    let result = placement(row.state, state, names_product, &product.name);
    Ok(Look { url, result })
}

/// Keeps what a read found. Nothing when the thread changed meanwhile. A round without news keeps only when it read the
/// page: a new revision would refuse the edit a person has open, and move the thread to the top of the list every day.
pub(crate) async fn store_look(
    cx: &ModuleContext,
    call: &Call,
    txn: &TenantTxn,
    row: &thread::Model,
    seen: Look,
    asks: Asks,
) -> ApiResult<Option<thread::Model>> {
    let now = cx.now();
    let Placement { state, problem } = seen.result;
    let has_news = state != row.state || problem != row.placement_problem;
    let is_new_version = has_news || asks == Asks::Person;
    let mut change = thread::ActiveModel {
        placement_checked_at: Set(Some(now)),
        ..Default::default()
    };
    if is_new_version {
        change.state = Set(state);
        change.placement_problem = Set(problem.clone());
        change.updated_at = Set(now);
    }
    let more = i32::from(is_new_version);
    let saved = thread::Entity::update_many()
        .set(change)
        .col_expr(
            thread::Column::Revision,
            Expr::col(thread::Column::Revision).add(more),
        )
        .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(thread::Column::Id.eq(row.id))
        .filter(thread::Column::Revision.eq(row.revision))
        .exec_with_returning(txn.conn())
        .await?;
    let Some(saved) = saved.into_iter().next() else {
        return Ok(None);
    };
    let moved = asks == Asks::Round && state != row.state;
    if moved {
        let found = Found {
            url: &seen.url,
            state,
            problem: problem.as_deref(),
        };
        record(cx, call, txn, &saved, found).await?;
    }
    Ok(Some(saved))
}

/// A mention that appeared or went away.
struct Found<'a> {
    url: &'a str,
    state: ThreadState,
    problem: Option<&'a str>,
}

/// Lets an alert say that a mention appeared or went away.
async fn record(
    cx: &ModuleContext,
    call: &Call,
    txn: &TenantTxn,
    row: &thread::Model,
    found: Found<'_>,
) -> ApiResult<()> {
    let Some(research) = optional::<dyn Research>(cx, txn.scope()).await? else {
        return Ok(());
    };
    let seen = Seen {
        run: RunId::new(cx.ids()),
        project: ProjectId::from(row.project_id),
        at: cx.now(),
    };
    let thread = row.id.to_string();
    let run = match found.state {
        ThreadState::Live => mention_live(seen, &thread, found.url),
        ThreadState::Removed => mention_removed(seen, &thread, found.url, found.problem),
        _ => return Ok(()),
    };
    research.record(call, txn, run).await??;
    Ok(())
}

async fn read(
    cx: &ModuleContext,
    scope: &TenantScope,
    id: Uuid,
) -> Result<Option<thread::Model>, DbErr> {
    let txn = cx.txn(scope).await?;
    let row = threads::find_by_id(&txn, id).await?;
    txn.rollback().await?;
    Ok(row)
}

/// Gives the page its turn before anything is read, so a read that fails waits for the next day, and of two jobs at once
/// only one reads.
async fn take_turn(
    cx: &ModuleContext,
    scope: &TenantScope,
    row: &thread::Model,
) -> Result<bool, DbErr> {
    let txn = cx.txn(scope).await?;
    let change = thread::ActiveModel {
        placement_round_at: Set(Some(cx.now())),
        ..Default::default()
    };
    let turn = thread::Column::PlacementRoundAt;
    let as_read = match row.placement_round_at {
        Some(at) => turn.eq(at),
        None => turn.is_null(),
    };
    let taken = thread::Entity::update_many()
        .set(change)
        .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(thread::Column::Id.eq(row.id))
        .filter(as_read)
        .exec(txn.conn())
        .await?;
    txn.commit().await?;
    Ok(taken.rows_affected == 1)
}

/// Queues the read after this one, from the thread as it is now.
async fn queue_next(cx: &ModuleContext, scope: &TenantScope, id: Uuid) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    let row = threads::find_by_id(&txn, id).await?;
    if let Some(row) = row {
        follow_later(cx, &txn, &row).await?;
    }
    txn.commit().await?;
    Ok(())
}

async fn check(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    row: &thread::Model,
) -> ApiResult<()> {
    let seen = look(cx, scope, call, row).await?;
    let txn = cx.txn(scope).await?;
    store_look(cx, call, &txn, row, seen, Asks::Round).await?;
    txn.commit().await?;
    Ok(())
}

/// Begins the reads again after the module was off. A page that was due in the meantime is read at once.
pub(crate) struct FollowAgain;

#[async_trait]
impl Resume for FollowAgain {
    async fn resume(&self, cx: &ModuleContext, txn: &TenantTxn) -> Result<(), JobError> {
        let threads = thread::Entity::find()
            .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(thread::Column::State.is_in([ThreadState::Agreed, ThreadState::Live]))
            .all(txn.conn())
            .await?;
        for row in threads.iter().filter(|row| is_followed(row)) {
            cx.jobs().withdraw(txn, &LOOK, row.id).await?;
            follow_later(cx, txn, row).await?;
        }
        Ok(())
    }
}

struct CheckPlacement;

#[async_trait]
impl JobHandler<ModuleContext> for CheckPlacement {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let Some(row) = read(cx, &scope, id).await? else {
            return Ok(());
        };
        let is_due = is_followed(&row) && due(&row, delay(cx)) <= cx.now();
        if is_due && take_turn(cx, &scope, &row).await? {
            // A workspace that is gone takes its threads with it.
            let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
                return Ok(());
            };
            // The demo reads no page of another site.
            if workspace.kind == WorkspaceKind::Demo {
                return Ok(());
            }
            let call = cx.call(&workspace);
            if let Err(error) = check(cx, &scope, &call, &row).await {
                tracing::warn!(code = %error.problem.code, "{NOT_CHECKED}");
            }
        }
        queue_next(cx, &scope, id).await
    }

    /// A read that gave up still queues the next one, so the chain of a thread does not break. One the host cancelled
    /// because the module stayed off does not: [`FollowAgain`] begins a new chain.
    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        if matches!(end, JobEnd::Cancelled) {
            return Ok(());
        }
        let (scope, id) = (job.scope()?, job.record()?);
        if let Some(row) = read(cx, &scope, id).await? {
            take_turn(cx, &scope, &row).await?;
        }
        queue_next(cx, &scope, id).await
    }
}
