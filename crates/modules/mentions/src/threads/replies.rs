// SPDX-License-Identifier: Apache-2.0
//! The replies of a thread. A reply is recorded or taken away while its thread is held, so of two at once the second
//! works from what the first left.

use ever_pinler_core::contract::Call;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{Research, RunId};
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _};
use time::OffsetDateTime;
use uuid::Uuid;

use super::change;
use crate::domain::threads::kinds::{PitchPurpose, ReplyOrigin, ThreadState};
use crate::domain::threads::notices::{Seen, needs_you};
use crate::domain::threads::requests::{reply_requests, state_after_reply};
use crate::domain::threads::timing::{is_latest, later};
use crate::domain::threads::view::ReplyView;
use crate::neighbours::optional;
use crate::tables::thread::Requests;
use crate::tables::{reply, thread};

/// A reply before its row is there.
#[derive(Debug, Clone)]
pub(crate) struct NewReply {
    pub(crate) text: String,
    pub(crate) received_at: OffsetDateTime,
    pub(crate) origin: ReplyOrigin,
    /// Whether a person records it themselves, whatever the origin says.
    pub(crate) in_person: bool,
}

impl From<reply::Model> for ReplyView {
    fn from(row: reply::Model) -> Self {
        Self {
            id: row.id,
            thread_id: row.thread_id,
            text: row.text,
            received_at: row.received_at,
            origin: row.origin,
            requests: row.requests.0,
            created_at: row.created_at,
        }
    }
}

/// The replies of a thread, the oldest first.
pub(crate) async fn of(txn: &TenantTxn, thread: Uuid) -> Result<Vec<reply::Model>, DbErr> {
    reply::Entity::find()
        .filter(reply::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(reply::Column::ThreadId.eq(thread))
        .order_by_asc(reply::Column::ReceivedAt)
        .order_by_asc(reply::Column::CreatedAt)
        .all(txn.conn())
        .await
}

/// The texts a message answers, which it may quote. Only an answer has any.
pub(crate) async fn texts_for(
    txn: &TenantTxn,
    purpose: PitchPurpose,
    thread: Option<Uuid>,
) -> Result<Vec<String>, DbErr> {
    let answered = thread.filter(|_| purpose == PitchPurpose::Answer);
    let Some(thread) = answered else {
        return Ok(Vec::new());
    };
    let replies = of(txn, thread).await?;
    Ok(replies.into_iter().map(|reply| reply.text).collect())
}

/// The reply that came last.
pub(crate) async fn latest(txn: &TenantTxn, thread: Uuid) -> Result<Option<reply::Model>, DbErr> {
    reply::Entity::find()
        .filter(reply::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(reply::Column::ThreadId.eq(thread))
        .order_by_desc(reply::Column::ReceivedAt)
        .order_by_desc(reply::Column::CreatedAt)
        .one(txn.conn())
        .await
}

/// Keeps a reply in a thread that is held. The latest one says where the thread stands; one that is older than the last
/// message is kept without moving it, and so is one an agent or a program records after they declined, because only a
/// person takes back a no. When an agent recorded a reply that waits for the person, nobody was there to read
/// it, so it can raise an alert.
pub(crate) async fn record(
    cx: &ModuleContext,
    call: &Call,
    txn: &TenantTxn,
    held: thread::Model,
    page: &str,
    new: NewReply,
) -> ApiResult<thread::Model> {
    let requests = reply_requests(&new.text);
    let is_latest = is_latest(
        held.last_outgoing_at,
        held.last_incoming_at,
        new.received_at,
    );
    let id = cx.ids().next();
    let row = reply::ActiveModel {
        id: Set(id),
        workspace_id: Set(held.workspace_id),
        project_id: Set(held.project_id),
        thread_id: Set(held.id),
        text: Set(new.text),
        received_at: Set(new.received_at),
        origin: Set(new.origin),
        requests: Set(Requests(requests.clone())),
        created_at: Set(cx.now()),
    };
    reply::Entity::insert(row).exec(txn.conn()).await?;
    let waits_unread = is_latest && !requests.is_empty() && new.origin == ReplyOrigin::Agent;
    if waits_unread && let Some(research) = optional::<dyn Research>(cx, txn.scope()).await? {
        let seen = Seen {
            run: RunId::new(cx.ids()),
            project: ProjectId::from(held.project_id),
            at: cx.now(),
        };
        let (thread, reply) = (held.id.to_string(), id.to_string());
        let run = needs_you(seen, &thread, &reply, page, &requests);
        research.record(call, txn, run).await??;
    }
    let mut next = thread::ActiveModel {
        last_incoming_at: Set(Some(later(held.last_incoming_at, new.received_at))),
        ..Default::default()
    };
    if is_latest {
        if new.in_person || held.state != ThreadState::Declined {
            next.state = Set(state_after_reply(&requests));
        }
        next.reasons = Set(Requests(requests));
    }
    Ok(change(cx, txn, &held, next).await?)
}

/// Takes a reply out of a thread that is held, with its text. The thread keeps its state and reads its last reply from
/// the ones left. Nothing when the reply is not in it.
pub(crate) async fn remove(
    cx: &ModuleContext,
    txn: &TenantTxn,
    held: &thread::Model,
    id: Uuid,
) -> Result<Option<thread::Model>, DbErr> {
    let removed = reply::Entity::delete_many()
        .filter(reply::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(reply::Column::Id.eq(id))
        .filter(reply::Column::ThreadId.eq(held.id))
        .exec(txn.conn())
        .await?;
    if removed.rows_affected == 0 {
        return Ok(None);
    }
    let last = latest(txn, held.id).await?;
    let received_at = last.as_ref().map(|last| last.received_at);
    let next = thread::ActiveModel {
        last_incoming_at: Set(received_at),
        reasons: Set(last.map_or_default(|last| last.requests)),
        ..Default::default()
    };
    change(cx, txn, held, next).await.map(Some)
}
