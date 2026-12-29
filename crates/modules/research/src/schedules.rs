// SPDX-License-Identifier: Apache-2.0
//! The schedules as they are stored. A schedule is due at its next time; each turn moves that time on by whole
//! intervals past now, so a server that slept runs a missed schedule once and not once for every turn it missed. Two
//! turns at once need no lock: the request key of the run keeps one, and the key of the next turn joins their chains.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveValue, ColumnTrait as _, EntityTrait as _, IntoActiveModel as _, QueryFilter as _,
    QueryOrder as _, QuerySelect as _,
};
use serde_json::{Map, Value};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::clock::ChosenTime;
use crate::tables::schedule::{self, Column, Entity};

/// A schedule to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewSchedule {
    pub(crate) id: Uuid,
    pub(crate) project: Uuid,
    pub(crate) provider: String,
    pub(crate) capability: String,
    pub(crate) input: Map<String, Value>,
    pub(crate) interval_minutes: i32,
    /// The hour somebody chose for its runs.
    pub(crate) chosen: Option<ChosenTime>,
    pub(crate) first_run_at: OffsetDateTime,
    pub(crate) at: OffsetDateTime,
}

/// The first run of a schedule nobody chose an hour for: one interval from now, as in the old app.
pub(crate) fn one_interval_from(now: OffsetDateTime, interval_minutes: i32) -> OffsetDateTime {
    now + Duration::minutes(interval_minutes.into())
}

/// Stores an enabled schedule. Nothing is stored, and the answer is false, when a schedule with this id is there.
pub(crate) async fn insert(
    txn: &TenantTxn,
    workspace: Uuid,
    new: NewSchedule,
) -> Result<bool, DbErr> {
    let row = schedule::ActiveModel {
        workspace_id: ActiveValue::Set(workspace),
        id: ActiveValue::Set(new.id),
        project_id: ActiveValue::Set(new.project),
        provider_id: ActiveValue::Set(new.provider),
        capability: ActiveValue::Set(new.capability),
        input: ActiveValue::Set(Value::Object(new.input)),
        interval_minutes: ActiveValue::Set(new.interval_minutes),
        at_minute: ActiveValue::Set(new.chosen.map(ChosenTime::at_minute)),
        on_weekday: ActiveValue::Set(new.chosen.and_then(ChosenTime::on_weekday)),
        next_run_at: ActiveValue::Set(new.first_run_at),
        enabled: ActiveValue::Set(true),
        created_at: ActiveValue::Set(new.at),
    };
    let once = OnConflict::columns([Column::WorkspaceId, Column::Id])
        .do_nothing()
        .to_owned();
    let written = Entity::insert(row)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(written == 1)
}

/// A schedule of a project.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<schedule::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::Id.eq(id))
        .one(txn.conn())
        .await
}

/// A schedule of the workspace, of any project.
pub(crate) async fn find_any(txn: &TenantTxn, id: Uuid) -> Result<Option<schedule::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(id))
        .one(txn.conn())
        .await
}

/// A page of the schedules of a project, the newest first.
pub(crate) async fn page(
    txn: &TenantTxn,
    project: Uuid,
    (limit, offset): (u64, u64),
) -> Result<Vec<schedule::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await
}

/// Pauses or resumes a schedule.
pub(crate) async fn set_enabled(
    txn: &TenantTxn,
    row: schedule::Model,
    enabled: bool,
) -> Result<schedule::Model, DbErr> {
    let mut changed = row.into_active_model();
    changed.enabled = ActiveValue::Set(enabled);
    write(txn, changed).await
}

/// Moves the next time of a schedule on.
pub(crate) async fn move_on(
    txn: &TenantTxn,
    row: schedule::Model,
    next: OffsetDateTime,
) -> Result<schedule::Model, DbErr> {
    let mut changed = row.into_active_model();
    changed.next_run_at = ActiveValue::Set(next);
    write(txn, changed).await
}

async fn write(txn: &TenantTxn, changed: schedule::ActiveModel) -> Result<schedule::Model, DbErr> {
    Entity::update(changed)
        .validate()?
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .exec(txn.conn())
        .await
}

/// The time after a turn that was due at `due` and runs at `now`: whole intervals on, past now.
pub(crate) fn next_after(
    due: OffsetDateTime,
    interval_minutes: i32,
    now: OffsetDateTime,
) -> OffsetDateTime {
    let interval = i64::from(interval_minutes.max(1)) * 60;
    let missed = (now - due).max(Duration::ZERO).whole_seconds();
    let turns = missed / interval + 1;
    due + Duration::seconds(turns.saturating_mul(interval))
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_turn_moves_on_by_whole_intervals_past_now() {
        let due = datetime!(2026-03-01 10:00 UTC);
        assert_eq!(next_after(due, 60, due), datetime!(2026-03-01 11:00 UTC));
        let late = datetime!(2026-03-01 10:59 UTC);
        assert_eq!(next_after(due, 60, late), datetime!(2026-03-01 11:00 UTC));
        let slept = datetime!(2026-03-01 13:30 UTC);
        assert_eq!(next_after(due, 60, slept), datetime!(2026-03-01 14:00 UTC));
        let early = datetime!(2026-03-01 09:00 UTC);
        assert_eq!(next_after(due, 15, early), datetime!(2026-03-01 10:15 UTC));
    }
}
