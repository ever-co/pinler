// SPDX-License-Identifier: Apache-2.0
//! How many tries there were in the last hour: of a workspace, of a project, and of a project at each host.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, OnConflict};
use time::{Duration, OffsetDateTime};

use super::rules::LinkRules;
use crate::tables::link_count;

const HOUR: Duration = Duration::hours(1);
/// The row of all hosts together. No host has that name.
const ALL_HOSTS: &str = "";
/// The row of all projects together. No project has that id.
const ALL_PROJECTS: Uuid = Uuid::nil();

/// What a try has to keep to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits<'a> {
    pub(super) rules: &'a LinkRules,
    /// How many tries the workspace has in an hour.
    pub(super) of_workspace: i32,
}

/// Counts a try at a host. `Some`: there is no room for it before that time, and the transaction has to be taken back.
pub(super) async fn count_a_try(
    txn: &TenantTxn,
    project: Uuid,
    host: &str,
    limits: &Limits<'_>,
    now: OffsetDateTime,
) -> Result<Option<OffsetDateTime>, DbErr> {
    let rules = limits.rules;
    // Everybody takes the rows in this order, so nobody waits for somebody who waits for them.
    let limits = [
        (ALL_PROJECTS, ALL_HOSTS, limits.of_workspace),
        (project, ALL_HOSTS, rules.tries_in_an_hour),
        (project, host, rules.tries_of_a_host_in_an_hour),
    ];
    for (project, host, most) in limits {
        let row = Row { txn, project, host };
        row.begin(now).await?;
        if !row.take_one(most).await? {
            let since = row.since().await?;
            return Ok(Some(since.unwrap_or(now) + HOUR));
        }
    }
    Ok(None)
}

/// Forgets the hours of a project at each host that are over. The row of all hosts stays, because a try holds it while
/// it waits for the row of its host.
pub(super) async fn forget(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    link_count::Entity::delete_many()
        .filter(link_count::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(link_count::Column::ProjectId.eq(project))
        .filter(link_count::Column::Host.ne(ALL_HOSTS))
        .filter(link_count::Column::Since.lte(now - HOUR))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// An hour of tries.
struct Row<'a> {
    txn: &'a TenantTxn,
    project: Uuid,
    host: &'a str,
}

impl Row<'_> {
    fn key(&self) -> (Uuid, Uuid, String) {
        let workspace = self.txn.scope().workspace().uuid();
        (workspace, self.project, self.host.to_owned())
    }

    /// Begins an hour where none is under way.
    async fn begin(&self, now: OffsetDateTime) -> Result<(), DbErr> {
        let (workspace_id, project_id, host) = self.key();
        let row = link_count::ActiveModel {
            workspace_id: Set(workspace_id),
            project_id: Set(project_id),
            host: Set(host),
            since: Set(now),
            tries: Set(0),
        };
        let over = Expr::col((link_count::Entity, link_count::Column::Since)).lte(now - HOUR);
        let anew = OnConflict::columns([
            link_count::Column::WorkspaceId,
            link_count::Column::ProjectId,
            link_count::Column::Host,
        ])
        .update_columns([link_count::Column::Since, link_count::Column::Tries])
        .action_and_where(over)
        .to_owned();
        let row = link_count::Entity::insert(row).on_conflict(anew);
        row.exec_without_returning(self.txn.conn()).await?;
        Ok(())
    }

    /// Counts one more. `false`: the hour is full.
    async fn take_one(&self, most: i32) -> Result<bool, DbErr> {
        let (workspace, project, host) = self.key();
        let tries = Expr::col(link_count::Column::Tries);
        let counted = link_count::Entity::update_many()
            .col_expr(link_count::Column::Tries, tries.add(1))
            .filter(link_count::Column::WorkspaceId.eq(workspace))
            .filter(link_count::Column::ProjectId.eq(project))
            .filter(link_count::Column::Host.eq(host))
            .filter(link_count::Column::Tries.lt(most))
            .exec(self.txn.conn())
            .await?;
        Ok(counted.rows_affected == 1)
    }

    async fn since(&self) -> Result<Option<OffsetDateTime>, DbErr> {
        let row = link_count::Entity::find_by_id(self.key());
        let row = row.one(self.txn.conn()).await?;
        Ok(row.map(|row| row.since))
    }
}
