// SPDX-License-Identifier: Apache-2.0
//! The clock of the nightly compare. Whoever changes somebody leaves nothing here, so no two changes of a project wait for
//! each other. Instead the server asks in the night which projects changed since they were compared, and queues one job for
//! each of them. It also forgets what was kept of merges nobody can take back any more.

use std::collections::BTreeSet;
use std::time::Duration as Every;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TaskName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn, Txn};
use ever_pinler_jobs::{IntervalTask, JobError, NewJob, TaskHandler};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{IntoActiveModel as _, QueryOrder as _, QuerySelect as _};
use time::macros::time;
use time::{Duration, OffsetDateTime, Time, UtcOffset};

use crate::jobs::COMPARE_PEOPLE;
use crate::people::People;
use crate::same::undo;
use crate::tables::{company, compare, duplicate, night, person};

/// How often the server asks whether a night began.
const EVERY: Every = Every::from_hours(1);

/// When the night begins, and over how many minutes of it the projects are spread.
const BEGINS: Time = time!(02:00);
const SPREAD: i64 = 120;

/// A change can be kept so long after the moment it says. One from shortly before a compare counts again for the next one.
const LATE: Duration = Duration::HOUR;

/// What the log says about a workspace that has to wait for the next hour.
const NOT_ASKED: &str =
    "Which people of a workspace changed could not be asked. It is tried again in an hour.";

/// The task that finds the projects to compare.
pub(crate) fn task() -> IntervalTask<ModuleContext> {
    let name = TaskName::from_static("people-nights");
    IntervalTask::new(name, EVERY, FindChanged)
}

/// When the last night began.
fn last_night(now: OffsetDateTime) -> OffsetDateTime {
    let now = now.to_offset(UtcOffset::UTC);
    let tonight = now.replace_time(BEGINS);
    if tonight <= now {
        tonight
    } else {
        tonight - Duration::DAY
    }
}

/// When a project has its turn. Not every one begins at the same moment.
fn turn(project: ProjectId, night: OffsetDateTime) -> OffsetDateTime {
    let minutes = i64::from(project.uuid().as_bytes()[15]) % SPREAD;
    night + Duration::minutes(minutes)
}

struct FindChanged;

#[async_trait]
impl TaskHandler<ModuleContext> for FindChanged {
    async fn run(&self, cx: &ModuleContext) -> Result<(), JobError> {
        let night = last_night(cx.now());
        let txn = cx.db().plain_txn().await?;
        let waiting: Vec<Uuid> = night::Entity::find()
            .select_only()
            .column(night::Column::WorkspaceId)
            .filter(night::Column::LookedAt.lt(night))
            .order_by_asc(night::Column::LookedAt)
            .into_tuple()
            .all(txn.conn())
            .await?;
        txn.commit().await?;
        for workspace in waiting {
            if let Err(error) = ask(cx, WorkspaceId(workspace), night).await {
                tracing::warn!(%error, "{NOT_ASKED}");
            }
        }
        Ok(())
    }
}

/// Queues a compare for each project of the workspace in which something changed.
async fn ask(
    cx: &ModuleContext,
    workspace: WorkspaceId,
    night: OffsetDateTime,
) -> Result<(), DbErr> {
    let txn = cx.txn(&TenantScope::for_workspace(workspace)).await?;
    for project in projects(&txn, workspace).await? {
        let people = People {
            cx,
            txn: &txn,
            project,
        };
        if people.changed_since_compared().await? {
            let id = project.uuid();
            let once = format!("{id}:{}", night.unix_timestamp());
            let job = NewJob::about(COMPARE_PEOPLE, id).key(once);
            cx.jobs().add(&txn, job.at(turn(project, night))).await?;
        }
    }
    undo::forget_old(cx, &txn).await?;
    night::Entity::update_many()
        .col_expr(night::Column::LookedAt, Expr::value(cx.now()))
        .filter(night::Column::WorkspaceId.eq(workspace.uuid()))
        .exec(txn.conn())
        .await?;
    txn.commit().await
}

/// The projects of a workspace with people or companies.
async fn projects(txn: &TenantTxn, workspace: WorkspaceId) -> Result<BTreeSet<ProjectId>, DbErr> {
    let with_people: Vec<Uuid> = person::Entity::find()
        .select_only()
        .column(person::Column::ProjectId)
        .distinct()
        .filter(person::Column::WorkspaceId.eq(workspace.uuid()))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let with_companies: Vec<Uuid> = company::Entity::find()
        .select_only()
        .column(company::Column::ProjectId)
        .distinct()
        .filter(company::Column::WorkspaceId.eq(workspace.uuid()))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let all = with_people.into_iter().chain(with_companies);
    Ok(all.map(ProjectId::from).collect())
}

impl People<'_> {
    /// How many people and companies there are to compare.
    pub(super) async fn how_many(&self) -> Result<i64, DbErr> {
        let people = person::Entity::find().filter(self.persons());
        let companies = company::Entity::find().filter(self.companies());
        let conn = self.txn.conn();
        let count = people.count(conn).await? + companies.count(conn).await?;
        Ok(i64::try_from(count).unwrap_or(i64::MAX))
    }

    /// When the project was compared last.
    pub(crate) async fn compared(&self) -> Result<Option<compare::Model>, DbErr> {
        let here = (self.workspace(), self.project.uuid());
        let last = compare::Entity::find_by_id(here).one(self.txn.conn());
        last.await
    }

    /// Whether a compare can say something else than the last one: somebody or a company came, changed or went, or a
    /// person decided about a pair, and so another one of the same people has its turn.
    async fn changed_since_compared(&self) -> Result<bool, DbErr> {
        let Some(last) = self.compared().await? else {
            return Ok(true);
        };
        let since = last.compared_at - LATE;
        let conn = self.txn.conn();
        let people = self.persons().add(person::Column::UpdatedAt.gte(since));
        if person::Entity::find().filter(people).exists(conn).await? {
            return Ok(true);
        }
        let companies = self.companies().add(company::Column::UpdatedAt.gte(since));
        if company::Entity::find()
            .filter(companies)
            .exists(conn)
            .await?
        {
            return Ok(true);
        }
        let decided = duplicate::Entity::find()
            .filter(duplicate::Column::WorkspaceId.eq(self.workspace()))
            .filter(duplicate::Column::ProjectId.eq(self.project.uuid()))
            .filter(duplicate::Column::DecidedAt.gte(since));
        Ok(decided.exists(conn).await? || self.how_many().await? != last.counted)
    }
}

/// Notes that a project was compared.
pub(super) async fn note(
    cx: &ModuleContext,
    scope: &TenantScope,
    done: compare::Model,
) -> Result<(), DbErr> {
    use compare::Column as C;
    let txn = cx.txn(scope).await?;
    let once = OnConflict::columns([C::WorkspaceId, C::ProjectId])
        .update_columns([C::ComparedAt, C::Counted])
        .to_owned();
    compare::Entity::insert(done.into_active_model().reset_all())
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    txn.commit().await
}

/// Has the server ask about this workspace from the next night on. It is said once, with the first person it gets to know.
pub(crate) async fn ask_about(
    txn: &TenantTxn,
    workspace: WorkspaceId,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = night::ActiveModel {
        workspace_id: Set(workspace.uuid()),
        looked_at: Set(now),
    };
    night::Entity::insert(row)
        .on_conflict(OnConflict::new().do_nothing().to_owned())
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Everybody of a workspace moves to another one, and the server asks about that one instead.
pub(crate) async fn relocate(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
    use night::Column as C;
    let of = |workspace: WorkspaceId| C::WorkspaceId.eq(workspace.uuid());
    let knows = night::Entity::find().filter(of(to));
    if knows.exists(txn.conn()).await? {
        let gone = night::Entity::delete_many().filter(of(from));
        return gone.exec(txn.conn()).await.map(drop);
    }
    night::Entity::update_many()
        .col_expr(C::WorkspaceId, Expr::value(to.uuid()))
        .filter(of(from))
        .exec(txn.conn())
        .await
        .map(drop)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_night_begins_at_two_and_every_project_has_its_turn_in_it() {
        for (now, night) in [
            (
                datetime!(2026-12-02 01:59 UTC),
                datetime!(2026-12-01 02:00 UTC),
            ),
            (
                datetime!(2026-12-02 02:00 UTC),
                datetime!(2026-12-02 02:00 UTC),
            ),
            (
                datetime!(2026-12-02 03:59 +2),
                datetime!(2026-12-01 02:00 UTC),
            ),
            (
                datetime!(2026-12-02 23:00 UTC),
                datetime!(2026-12-02 02:00 UTC),
            ),
        ] {
            assert_eq!(last_night(now), night, "{now}");
        }
        let night = datetime!(2026-12-02 02:00 UTC);
        for (project, turns) in [
            (30, datetime!(2026-12-02 02:30 UTC)),
            (150, datetime!(2026-12-02 02:30 UTC)),
        ] {
            let project = ProjectId::from(Uuid::from_u128(project));
            assert_eq!(turn(project, night), turns);
        }
    }
}
