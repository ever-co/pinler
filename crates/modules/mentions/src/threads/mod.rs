// SPDX-License-Identifier: Apache-2.0
//! The stored threads of a project. A thread changes in the transaction that records the message behind the change.

pub(crate) mod lists;
pub(crate) mod replies;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::Expr;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _};
use time::OffsetDateTime;
use uuid::Uuid;

use self::lists::Opening;
use crate::domain::pitches::sentences::{NEEDS_YOU, NO_REPLY_YET};
use crate::domain::pitches::view::ProspectLabel;
use crate::domain::threads::kinds::{PitchPurpose, ThreadState};
use crate::domain::threads::refusals::outgoing_refusal;
use crate::domain::threads::timing::{FollowUpSettings, ThreadTiming};
use crate::domain::threads::view::{FollowUpView, ThreadView};
use crate::tables::thread::Requests;
use crate::tables::{pitch, thread};

/// What the timing of a stored thread depends on.
pub(crate) fn timing(row: &thread::Model) -> ThreadTiming {
    ThreadTiming {
        state: row.state,
        follow_ups_sent: row.follow_ups_sent.unsigned_abs(),
        last_outgoing_at: row.last_outgoing_at,
    }
}

/// What the operations answer for a stored thread.
pub(crate) fn view(
    row: thread::Model,
    prospect: ProspectLabel,
    opening: &Opening,
    settings: FollowUpSettings,
    now: OffsetDateTime,
) -> ThreadView {
    let timing = timing(&row);
    ThreadView {
        id: row.id,
        prospect_id: row.prospect_id,
        prospect,
        opening_pitch_id: opening.id,
        recipient: row.recipient,
        recipient_name: row.recipient_name,
        subject: opening.subject.clone(),
        target_url: opening.target_url.clone(),
        state: row.state,
        reasons: row.reasons.0,
        follow_ups_sent: timing.follow_ups_sent,
        follow_up: FollowUpView::new(&timing, settings, now),
        last_outgoing_at: row.last_outgoing_at,
        last_incoming_at: row.last_incoming_at,
        note: row.note,
        placement_url: row.placement_url,
        placement_checked_at: row.placement_checked_at,
        placement_problem: row.placement_problem,
        revision: row.revision,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<thread::Model>, DbErr> {
    thread::Entity::find_by_id(id)
        .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(thread::Column::ProjectId.eq(project.uuid()))
        .one(txn.conn())
        .await
}

/// The thread of any project of the workspace, for whoever knows only its id.
pub(crate) async fn find_by_id(txn: &TenantTxn, id: Uuid) -> Result<Option<thread::Model>, DbErr> {
    thread::Entity::find_by_id(id)
        .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .one(txn.conn())
        .await
}

/// Takes a thread for the rest of the transaction and gives it as it is now.
pub(crate) async fn hold(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<thread::Model>, DbErr> {
    let held = thread::Entity::update_many()
        .col_expr(
            thread::Column::Revision,
            Expr::col(thread::Column::Revision),
        )
        .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(thread::Column::Id.eq(id))
        .filter(thread::Column::ProjectId.eq(project.uuid()))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(held.into_iter().next())
}

/// Changes a thread that is held, as a new revision.
pub(crate) async fn change(
    cx: &ModuleContext,
    txn: &TenantTxn,
    held: &thread::Model,
    next: thread::ActiveModel,
) -> Result<thread::Model, DbErr> {
    let next = thread::ActiveModel {
        id: Set(held.id),
        revision: Set(held.revision + 1),
        updated_at: Set(cx.now()),
        ..next
    };
    thread::Entity::update(next)
        .validate()?
        .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .exec(txn.conn())
        .await
}

/// The messages of a thread, the oldest first: the pitch that opened it, then follow-ups and answers, sent or not.
pub(crate) async fn messages(txn: &TenantTxn, thread: Uuid) -> Result<Vec<pitch::Model>, DbErr> {
    pitch::Entity::find()
        .filter(pitch::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(pitch::Column::ThreadId.eq(thread))
        .order_by_asc(pitch::Column::CreatedAt)
        .order_by_asc(pitch::Column::Id)
        .all(txn.conn())
        .await
}

/// The pitch that opened a thread, among its messages.
pub(crate) fn opening_in(messages: &[pitch::Model]) -> Option<&pitch::Model> {
    let mut messages = messages.iter();
    messages.find(|message| message.purpose == PitchPurpose::Pitch)
}

/// The pitch that opened a thread.
pub(crate) async fn opening(txn: &TenantTxn, thread: Uuid) -> Result<Option<pitch::Model>, DbErr> {
    pitch::Entity::find()
        .filter(pitch::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(pitch::Column::ThreadId.eq(thread))
        .filter(pitch::Column::Purpose.eq(PitchPurpose::Pitch))
        .one(txn.conn())
        .await
}

/// The thread a new pitch to a prospect would compete with. A redirected one gave way to another address and does not
/// count.
pub(crate) async fn active_of(
    txn: &TenantTxn,
    prospect: Uuid,
) -> Result<Option<thread::Model>, DbErr> {
    thread::Entity::find()
        .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(thread::Column::ProspectId.eq(prospect))
        .filter(thread::Column::State.ne(ThreadState::Redirected))
        .order_by_desc(thread::Column::CreatedAt)
        .one(txn.conn())
        .await
}

/// Opens the thread of a first pitch that went out now.
pub(crate) async fn open(
    cx: &ModuleContext,
    txn: &TenantTxn,
    sent: &pitch::Model,
) -> Result<Uuid, DbErr> {
    let now = cx.now();
    let id = cx.ids().next();
    let row = thread::ActiveModel {
        id: Set(id),
        workspace_id: Set(sent.workspace_id),
        project_id: Set(sent.project_id),
        prospect_id: Set(sent.prospect_id),
        recipient: Set(sent.recipient.clone()),
        recipient_name: Set(sent.recipient_name.clone()),
        state: Set(ThreadState::Sent),
        reasons: Set(Requests::default()),
        follow_ups_sent: Set(0),
        last_outgoing_at: Set(Some(now)),
        last_incoming_at: Set(None),
        note: Set(None),
        placement_url: Set(None),
        placement_checked_at: Set(None),
        placement_problem: Set(None),
        placement_round_at: Set(None),
        revision: Set(1),
        created_at: Set(now),
        updated_at: Set(now),
    };
    thread::Entity::insert(row).exec(txn.conn()).await?;
    Ok(id)
}

/// A follow-up or an answer of the thread went out now, so we wrote last again. A follow-up is counted. Where they
/// answered the follow-up or declined before it was recorded, the thread stays as it is: the message is a fact, and so is
/// what they said.
pub(crate) async fn wrote(
    cx: &ModuleContext,
    txn: &TenantTxn,
    message: &pitch::Model,
    thread: Uuid,
) -> Result<(), DbErr> {
    let project = ProjectId::from(message.project_id);
    let Some(held) = hold(txn, project, thread).await? else {
        return Ok(());
    };
    let is_follow_up = message.purpose == PitchPurpose::FollowUp;
    let mut next = thread::ActiveModel {
        follow_ups_sent: Set(held.follow_ups_sent + i32::from(is_follow_up)),
        last_outgoing_at: Set(Some(cx.now())),
        ..Default::default()
    };
    if outgoing_refusal(message.purpose, held.state).is_none() {
        next.state = Set(ThreadState::Sent);
    }
    change(cx, txn, &held, next).await?;
    Ok(())
}

/// Why a message cannot go out for what its thread says now. The first pitch has none yet.
pub(crate) async fn unwanted(
    txn: &TenantTxn,
    message: &pitch::Model,
) -> Result<Option<String>, DbErr> {
    let Some(id) = message.thread_id else {
        return Ok(None);
    };
    let thread = find_by_id(txn, id).await?;
    Ok(thread.and_then(|thread| outgoing_refusal(message.purpose, thread.state)))
}

/// Why no answer can be written for its thread now: only while the latest reply asks for nothing the person must decide.
pub(crate) async fn unanswerable(
    txn: &TenantTxn,
    message: &pitch::Model,
) -> Result<Option<&'static str>, DbErr> {
    let answered = message
        .thread_id
        .filter(|_| message.purpose == PitchPurpose::Answer);
    let Some(id) = answered else {
        return Ok(None);
    };
    let thread = find_by_id(txn, id).await?;
    if thread.is_some_and(|thread| thread.state == ThreadState::NeedsYou) {
        return Ok(Some(NEEDS_YOU));
    }
    let reply = replies::latest(txn, id).await?;
    Ok(reply.is_none().then_some(NO_REPLY_YET))
}
