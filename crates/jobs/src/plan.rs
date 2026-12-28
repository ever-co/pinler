// SPDX-License-Identifier: Apache-2.0
//! What happens to the jobs when their workspace is exported, erased or moved.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, HostPlan, Txn, move_rows};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::LockType;
use sea_orm::{ActiveValue, JsonValue, QuerySelect as _};
use time::OffsetDateTime;

use crate::table::{ActiveModel, Column, Entity, Model, State, of_another_workspace};

const JOBS: TableName = TableName::from_static("host_jobs");

/// Whether a server works on a job of the workspace now, with a hold that has not run out. Such a job keeps the
/// workspace it was claimed for until it ends. Until the transaction ends no server claims a job of the workspace: a
/// claim passes over the rows locked here, and takes them afterwards where they are then.
pub async fn job_runs_in(
    txn: &Txn,
    workspace: WorkspaceId,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let open = Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .filter(Column::State.ne(State::Ended))
        .lock(LockType::Update)
        .all(txn.conn())
        .await?;
    let runs = |job: &Model| {
        let is_worked_on = matches!(job.state, State::Running | State::Ending);
        is_worked_on && job.available_at > now
    };
    Ok(open.iter().any(runs))
}

/// The plan for the table of jobs.
#[derive(Debug, Clone, Copy, Default)]
pub struct JobsPlan;

#[async_trait]
impl HostPlan for JobsPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![JOBS]
    }

    /// Nothing: a job is work on records, and those are exported by their module.
    async fn export(
        &self,
        _: &Txn,
        _: &TableName,
        _: WorkspaceId,
        _: u64,
    ) -> Result<Vec<JsonValue>, DbErr> {
        Ok(Vec::new())
    }

    /// What was to be done goes on in the new workspace. A job that waits there already is not queued a second time.
    async fn relocate(&self, txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
        let with_key = Entity::find()
            .filter(Column::WorkspaceId.eq(from.uuid()))
            .filter(Column::OnlyOne.is_not_null())
            .all(txn.conn())
            .await?;
        for job in with_key {
            let key = job.only_one.as_deref().unwrap_or_default();
            let key = of_another_workspace(key, from, to);
            let same = Entity::find().filter(Column::OnlyOne.eq(key.as_str()));
            if same.one(txn.conn()).await?.is_some() {
                let twin = Entity::delete_by_id(job.id);
                twin.exec(txn.conn()).await?;
                continue;
            }
            let moved = ActiveModel {
                id: ActiveValue::Unchanged(job.id),
                only_one: ActiveValue::Set(Some(key)),
                ..Default::default()
            };
            Entity::update(moved).exec(txn.conn()).await?;
        }
        move_rows(txn, &JOBS, from, to).await
    }
}
