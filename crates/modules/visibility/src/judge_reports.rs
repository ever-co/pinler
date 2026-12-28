// SPDX-License-Identifier: Apache-2.0
//! The reports of the judge on the labelled set. The reports kept with the code go into the table of the installation
//! when a server starts and every six hours after, so a new version of the code brings its reports with it; the
//! settings page of a project reads the report of the judge that rules on its answers.

use std::time::Duration as Every;

use async_trait::async_trait;
use ever_pinler_core::name::TaskName;
use ever_pinler_db::DbErr;
use ever_pinler_jobs::{IntervalTask, JobError, TaskHandler};
use ever_pinler_judge_model::kept::{Kept, kept};
use ever_pinler_judge_model::score::Report;
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{QueryOrder, QuerySelect};
use time::{OffsetDateTime, Time};

use crate::tables::work::judge_report;

/// The task that keeps them.
pub(crate) fn task() -> IntervalTask<ModuleContext> {
    let name = TaskName::from_static("keep-judge-reports");
    IntervalTask::new(name, Every::from_hours(6), KeepReports).limit(Every::from_mins(1))
}

struct KeepReports;

#[async_trait]
impl TaskHandler<ModuleContext> for KeepReports {
    async fn run(&self, cx: &ModuleContext) -> Result<(), JobError> {
        keep(cx, &kept()).await?;
        Ok(())
    }
}

/// Writes reports into the table: a new one goes in, a kept one is brought up to date.
pub(crate) async fn keep(cx: &ModuleContext, reports: &[Kept]) -> Result<(), DbErr> {
    let txn = cx.db().plain_txn().await?;
    let now = cx.now();
    for one in reports {
        let results =
            serde_json::to_value(&one.report).map_err(|error| DbErr::Custom(error.to_string()))?;
        let row = judge_report::ActiveModel {
            id: Set(cx.ids().next()),
            judge_version: Set(one.report.judge_version.clone()),
            set_version: Set(one.report.set_version.clone()),
            results: Set(results),
            run_at: Set(one.measured_on.with_time(Time::MIDNIGHT).assume_utc()),
            model: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
        };
        let once = [
            judge_report::Column::JudgeVersion,
            judge_report::Column::SetVersion,
        ];
        let kept_up = [
            judge_report::Column::Results,
            judge_report::Column::RunAt,
            judge_report::Column::UpdatedAt,
        ];
        judge_report::Entity::insert(row)
            .on_conflict(OnConflict::columns(once).update_columns(kept_up).to_owned())
            .exec_without_returning(txn.conn())
            .await?;
    }
    txn.commit().await
}

/// The newest report of a judge version, and when it was measured. A row whose results no longer read is passed over.
pub(crate) async fn report_of(
    cx: &ModuleContext,
    version: &str,
) -> Result<Option<(Report, OffsetDateTime)>, DbErr> {
    let txn = cx.db().plain_txn().await?;
    let rows = judge_report::Entity::find()
        .filter(judge_report::Column::JudgeVersion.eq(version))
        .order_by_desc(judge_report::Column::RunAt)
        .limit(10)
        .all(txn.conn())
        .await?;
    txn.commit().await?;
    let read = rows.into_iter().find_map(|row| {
        let report = serde_json::from_value(row.results).ok()?;
        Some((report, row.run_at))
    });
    Ok(read)
}
