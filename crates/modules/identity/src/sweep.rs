// SPDX-License-Identifier: Apache-2.0
//! Every hour the workspaces of visitors whose seven days ended go, with everything in them, and so do the sessions,
//! links, ways to other servers and rate windows that ended a day ago, and the key sessions somebody signed out of.

use std::time::Duration as Every;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TaskName;
use ever_pinler_db::DbErr;
use ever_pinler_jobs::{IntervalTask, JobError, TaskHandler};
use ever_pinler_module_api::{ModuleContext, WorkspaceOrder};
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};
use time::Duration;

use crate::tables::{
    attempt, ended_key_session, link, person, rate_window, session, visitor_start,
};

/// How many ended visitors one turn takes at most, in batches.
const BATCH: u64 = 25;
const BATCHES: usize = 20;
/// What the log says when a turn fails, as before.
const FAILED: &str =
    "Expired anonymous workspaces could not be removed. They will be checked again.";
/// How long a row is kept after its end. An ended row counts as none, but a link opened late must still answer that it
/// ended, as the old server did an hour after the end.
const KEPT: Duration = Duration::DAY;
/// How long the end of a key session is remembered after its cookie ended by itself: longer than the clocks of two
/// servers differ, because the cookie is read by the clock of the one that is asked.
const REMEMBERED: Duration = Duration::HOUR;

/// The task of the module.
pub(crate) fn task() -> IntervalTask<ModuleContext> {
    let name = TaskName::from_static("sweep-visitors");
    IntervalTask::new(name, Every::from_hours(1), Sweep)
}

struct Sweep;

#[async_trait]
impl TaskHandler<ModuleContext> for Sweep {
    async fn run(&self, cx: &ModuleContext) -> Result<(), JobError> {
        let swept = sweep(cx).await;
        if swept.is_err() {
            tracing::error!("{FAILED}");
        }
        Ok(swept?)
    }
}

/// Removes the visitors whose time ended, each in a transaction of its own, then the rows that ended a day ago.
pub(crate) async fn sweep(cx: &ModuleContext) -> Result<(), DbErr> {
    for _ in 0..BATCHES {
        let ended = ended_starts(cx).await?;
        if ended.is_empty() {
            break;
        }
        for start in ended {
            end_visitor(cx, &start).await?;
        }
    }
    remove_ended(cx).await
}

/// Removes the sessions, links, ways to other servers and rate windows that ended a day ago, and what is remembered of
/// key sessions whose cookies ended. The ways to other servers that a session began go with it.
async fn remove_ended(cx: &ModuleContext) -> Result<(), DbErr> {
    let before = cx.now() - KEPT;
    let txn = cx.db().plain_txn().await?;
    let conn = txn.conn();
    session::Entity::delete_many()
        .filter(session::Column::EndsAt.lt(before))
        .exec(conn)
        .await?;
    ended_key_session::Entity::delete_many()
        .filter(ended_key_session::Column::EndsAt.lt(cx.now() - REMEMBERED))
        .exec(conn)
        .await?;
    link::Entity::delete_many()
        .filter(link::Column::EndsAt.lt(before))
        .exec(conn)
        .await?;
    attempt::Entity::delete_many()
        .filter(attempt::Column::EndsAt.lt(before))
        .exec(conn)
        .await?;
    rate_window::Entity::delete_many()
        .filter(rate_window::Column::EndsAt.lt(before))
        .exec(conn)
        .await?;
    txn.commit().await?;
    Ok(())
}

async fn ended_starts(cx: &ModuleContext) -> Result<Vec<visitor_start::Model>, DbErr> {
    let txn = cx.db().plain_txn().await?;
    let ended = visitor_start::Entity::find()
        .filter(visitor_start::Column::EndsAt.lt(cx.now()))
        .order_by_asc(visitor_start::Column::EndsAt)
        .limit(BATCH)
        .all(txn.conn())
        .await?;
    txn.commit().await?;
    Ok(ended)
}

/// Erases the workspace of a visitor and the visitor; their sessions and the note of their start go with them.
async fn end_visitor(cx: &ModuleContext, start: &visitor_start::Model) -> Result<(), DbErr> {
    let txn = cx.db().plain_txn().await?;
    let workspace = WorkspaceId(start.visitor_workspace_id);
    cx.workspaces()
        .order(&txn, WorkspaceOrder::Erase(workspace))
        .await?;
    person::Entity::delete_by_id(start.person_id)
        .exec(txn.conn())
        .await?;
    txn.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests;
