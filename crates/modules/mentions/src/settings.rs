// SPDX-License-Identifier: Apache-2.0
//! What a project wants of its prospects: the reasons that do not count, the languages to keep, the sites never to
//! approach, who its pitches are from, and when a follow-up is due.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::OnConflict;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use time::OffsetDateTime;

use crate::domain::pitches::message::Sender;
use crate::domain::reasons::ReasonKind;
use crate::domain::threads::timing::FollowUpSettings;
use crate::tables::settings::{self, SavedSender};

/// The settings of a project, or nothing where nobody needed them yet.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Option<settings::Model>, DbErr> {
    settings::Entity::find_by_id(project.uuid())
        .filter(settings::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .one(txn.conn())
        .await
}

/// Writes the changed columns of settings that are held.
async fn write(txn: &TenantTxn, change: settings::ActiveModel) -> Result<settings::Model, DbErr> {
    settings::Entity::update(change)
        .validate()?
        .filter(settings::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .exec(txn.conn())
        .await
}

/// Takes the settings of a project for the rest of the transaction, and makes their row when there is none. Whoever adds,
/// shortlists or blocks sites starts with this, so two such steps come one after the other.
pub(crate) async fn hold(
    txn: &TenantTxn,
    project: ProjectId,
    now: OffsetDateTime,
) -> Result<settings::Model, DbErr> {
    let first = settings::ActiveModel {
        project_id: Set(project.uuid()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        targeting_revision: Set(0),
        skip_reasons: Set(Vec::new()),
        languages: Set(Vec::new()),
        blocked_sites: Set(Vec::new()),
        sender: Set(None),
        follow_up_days: Set(FollowUpSettings::DEFAULT.days.cast_signed()),
        follow_up_limit: Set(FollowUpSettings::DEFAULT.limit.cast_signed()),
        changed_at: Set(None),
        created_at: Set(now),
    };
    let one_a_project = OnConflict::column(settings::Column::ProjectId)
        .update_column(settings::Column::ProjectId)
        .to_owned();
    settings::Entity::insert(first)
        .on_conflict(one_a_project)
        .exec_with_returning(txn.conn())
        .await
}

/// The kinds of reasons the targeting leaves out. A targeting saved while it still took "leaves you out" keeps working:
/// that kind is ignored.
pub(crate) fn left_out(saved: &[String]) -> Vec<ReasonKind> {
    let kinds = saved.iter().filter_map(|saved| {
        let mut all = ReasonKind::ALL.into_iter();
        all.find(|kind| kind.as_str() == saved && *kind != ReasonKind::LeavesYouOut)
    });
    kinds.collect()
}

/// Saves the targeting of settings that are held. Nothing when it has another revision by now.
pub(crate) async fn save_targeting(
    txn: &TenantTxn,
    held: settings::Model,
    revision: i32,
    skip_reasons: Vec<String>,
    languages: Vec<String>,
    now: OffsetDateTime,
) -> Result<Option<settings::Model>, DbErr> {
    if held.targeting_revision != revision {
        return Ok(None);
    }
    let same = held.skip_reasons == skip_reasons && held.languages == languages;
    if revision > 0 && same {
        return Ok(Some(held));
    }
    let row = settings::ActiveModel {
        project_id: Set(held.project_id),
        targeting_revision: Set(revision + 1),
        skip_reasons: Set(skip_reasons),
        languages: Set(languages),
        changed_at: Set(Some(now)),
        ..Default::default()
    };
    write(txn, row).await.map(Some)
}

/// Keeps the blocked sites of settings that are held.
pub(crate) async fn save_blocked(
    txn: &TenantTxn,
    held: &settings::Model,
    sites: Vec<String>,
    now: OffsetDateTime,
) -> Result<settings::Model, DbErr> {
    let row = settings::ActiveModel {
        project_id: Set(held.project_id),
        blocked_sites: Set(sites),
        changed_at: Set(Some(now)),
        ..Default::default()
    };
    write(txn, row).await
}

/// Who the pitches are from, once a person said it.
pub(crate) fn sender(settings: Option<&settings::Model>) -> Option<&Sender> {
    settings?.sender.as_ref().map(|saved| &saved.0)
}

/// Keeps who the pitches are from in settings that are held.
pub(crate) async fn save_sender(
    txn: &TenantTxn,
    held: &settings::Model,
    sender: Sender,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = settings::ActiveModel {
        project_id: Set(held.project_id),
        sender: Set(Some(SavedSender(sender))),
        changed_at: Set(Some(now)),
        ..Default::default()
    };
    write(txn, row).await?;
    Ok(())
}

/// When a follow-up is due, or the usual settings while nobody chose any.
pub(crate) fn follow_ups(settings: Option<&settings::Model>) -> FollowUpSettings {
    settings.map_or(FollowUpSettings::DEFAULT, |settings| FollowUpSettings {
        days: settings.follow_up_days.unsigned_abs(),
        limit: settings.follow_up_limit.unsigned_abs(),
    })
}

/// Keeps when a follow-up is due in settings that are held.
pub(crate) async fn save_follow_ups(
    txn: &TenantTxn,
    held: &settings::Model,
    follow_ups: FollowUpSettings,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = settings::ActiveModel {
        project_id: Set(held.project_id),
        follow_up_days: Set(follow_ups.days.cast_signed()),
        follow_up_limit: Set(follow_ups.limit.cast_signed()),
        changed_at: Set(Some(now)),
        ..Default::default()
    };
    write(txn, row).await?;
    Ok(())
}
