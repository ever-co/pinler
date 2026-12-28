// SPDX-License-Identifier: Apache-2.0
//! What we write next in a thread: a follow-up once one is due, an answer to an ordinary reply, or a fresh pitch to the
//! address a reply gave. Each opens as a draft, and goes the way of every pitch from there.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_text_rules::address::is_email;
use sea_orm::ActiveValue::Set;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::prospects::no_prospect;
use super::sender::BLANK;
use super::threads::{conflict, no_thread};
use super::{Opened, open};
use crate::domain::pitches::fields::Fields;
use crate::domain::pitches::message::footer_text;
use crate::domain::pitches::sentences::SHORTLIST_FIRST;
use crate::domain::pitches::view::PitchView;
use crate::domain::threads::kinds::{PitchPurpose, ThreadState};
use crate::domain::threads::refusals::{answer_refusal, follow_up_refusal, redirect_refusal};
use crate::domain::threads::steps::{quote_source, reply_subject};
use crate::domain::threads::timing::FollowUpSettings;
use crate::pitches::facts::{About, Facts};
use crate::pitches::{self as messages, NewPitch, label_of};
use crate::tables::kinds::ProspectState;
use crate::tables::{pitch, prospect, settings as settings_table, thread};
use crate::threads::{self as store, replies};
use crate::{prospects, settings};

const OPEN_MESSAGE: &str = "Finish the open message to this prospect first: send it, or skip it.";
const RECIPIENT: &str = "Give the new recipient as an e-mail address.";

pub(crate) fn settings_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_follow_up_settings"))
        .no_outside_text()
        .description("Read how many days a thread waits before a follow-up is due, and how many follow-ups it gets at most.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_settings_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("save_follow_up_settings"))
        .no_outside_text()
        .description("Save the follow-up delay, from 2 to 30 days, and the limit, from 0 to 2 follow-ups. 0 turns follow-ups off.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn follow_up_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("prepare_follow_up"))
        .undone_by(
            Undo::by(ToolName::from_static("skip_pitch"))
                .answer("pitchId", "id")
                .fixed("reason", "Taken back."),
        )
        .changes(super::shown::thread("Prepares a follow-up in this thread."))
        .description("Open a follow-up draft once one is due, with the thread's recipient, page and subject. Write it with submit_pitch_draft or write_pitch: short, pointing back to the first message, with no new claim. Approve, hand over and record it as sent like any pitch. Refused, with the next step, when none is due.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

pub(crate) fn answer_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("draft_outreach_reply"))
        .undone_by(
            Undo::by(ToolName::from_static("skip_pitch"))
                .answer("pitchId", "id")
                .fixed("reason", "Taken back."),
        )
        .changes(super::shown::thread("Drafts an answer in this thread."))
        .description("Open an answer draft for a thread in replied, then write it with submit_pitch_draft or write_pitch, using only facts the product profile gives. Refused for needs-you: that reply asks for something only the person decides, so tell them to answer it from their mail app.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

pub(crate) fn redirect_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("redirect_outreach_thread"))
        .changes(super::shown::thread("Writes to somebody else in this thread."))
        .description("When a reply names another person to write to, and the person confirms the address, end the thread as redirected and open a new pitch draft to that address for the same prospect.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("recipientName", BLANK)
}

/// The new address a reply gave.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = OutreachRedirectInput)]
pub(crate) struct RedirectInput {
    /// The address the reply gave.
    #[schema(format = Email, extensions(("x-trim" = json!(true)), ("x-message" = json!(RECIPIENT))))]
    recipient: String,
    #[schema(max_length = 120, extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true))))]
    recipient_name: Option<String>,
}

impl RedirectInput {
    /// What its description cannot say.
    pub(super) fn check(&self) -> Result<(), Problem> {
        if is_email(&self.recipient) {
            Ok(())
        } else {
            Err(Problem::bad_request(RECIPIENT))
        }
    }
}

/// Read the follow-up settings
///
/// How many days a thread waits without an answer before a follow-up is due, and how many follow-ups a thread gets at
/// most. A project that saved none gets 5 days and 2 follow-ups.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/outreach/follow-up-settings",
    operation_id = "getFollowUpSettings",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = FollowUpSettings))
)]
pub(crate) async fn get_follow_up_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<FollowUpSettings>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let saved = settings::find(&txn, opened.id).await?;
    txn.rollback().await?;
    Ok(Json(settings::follow_ups(saved.as_ref())))
}

/// Save the follow-up settings
///
/// Saves the delay, from 2 to 30 days, and the limit, from 0 to 2 follow-ups. A limit of 0 turns follow-ups off.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/outreach/follow-up-settings",
    operation_id = "saveFollowUpSettings",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = FollowUpSettings,
    responses((status = 200, description = "Successful response.", body = FollowUpSettings))
)]
pub(crate) async fn save_follow_up_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<FollowUpSettings>,
) -> ApiResult<Json<FollowUpSettings>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    settings::save_follow_ups(&txn, &held, input, cx.now()).await?;
    txn.commit().await?;
    Ok(Json(input))
}

/// A thread with its prospect, both held, and what a next message in it starts from.
struct Taken {
    row: thread::Model,
    prospect: prospect::Model,
    opening: pitch::Model,
    settings: Option<settings_table::Model>,
    facts: Facts,
}

/// The recipient and the subject of the next message, and what it is in its thread.
struct Next {
    purpose: PitchPurpose,
    thread: Option<Uuid>,
    recipient: Option<String>,
    recipient_name: Option<String>,
    subject: String,
}

impl Taken {
    async fn take(txn: &TenantTxn, opened: &Opened, facts: Facts, id: Uuid) -> ApiResult<Self> {
        let row = store::find(txn, opened.id, id).await?;
        let row = row.ok_or_else(no_thread)?;
        let prospect = prospects::hold(txn, opened.id, row.prospect_id).await?;
        let prospect = prospect.ok_or_else(no_prospect)?;
        let row = store::hold(txn, opened.id, id).await?;
        let row = row.ok_or_else(no_thread)?;
        let opening = store::opening(txn, row.id).await?;
        Ok(Self {
            opening: opening.ok_or_else(no_thread)?,
            settings: settings::find(txn, opened.id).await?,
            row,
            prospect,
            facts,
        })
    }

    /// A thread holds one open message at a time. Asking again for the same kind of message gives it back.
    async fn standing(
        &self,
        txn: &TenantTxn,
        purpose: PitchPurpose,
    ) -> ApiResult<Option<PitchView>> {
        let Some(open) = messages::open_of(txn, self.prospect.id).await? else {
            return Ok(None);
        };
        let is_same = open.thread_id == Some(self.row.id) && open.purpose == purpose;
        if !is_same {
            return Err(conflict(OPEN_MESSAGE).into());
        }
        Ok(Some(messages::view(open, label_of(&self.prospect))))
    }

    /// A follow-up or an answer goes where the thread goes, under its subject.
    fn in_thread(&self, purpose: PitchPurpose) -> Next {
        Next {
            purpose,
            thread: Some(self.row.id),
            recipient: self.row.recipient.clone(),
            recipient_name: self.row.recipient_name.clone(),
            subject: reply_subject(&self.opening.subject),
        }
    }

    /// Opens a draft without a text, about the page and the product page of the first message.
    async fn draft(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        opened: &Opened,
        next: Next,
    ) -> ApiResult<PitchView> {
        let sender = settings::sender(self.settings.as_ref());
        let fields = Fields {
            kind: self.opening.kind,
            recipient: next.recipient,
            recipient_name: next.recipient_name,
            target_url: self.opening.target_url.clone(),
            subject: next.subject,
            body: String::new(),
            footer: footer_text(sender),
        };
        let page_text = self.opening.page_text.as_deref();
        let texts = replies::texts_for(txn, next.purpose, next.thread).await?;
        let quotable = quote_source(next.purpose, page_text, &texts);
        let about = About {
            purpose: next.purpose,
            host: &self.prospect.host,
            quotable: quotable.as_deref(),
            consent_region: self.opening.consent_region,
        };
        let new = NewPitch {
            prospect: self.prospect.id,
            thread: next.thread,
            purpose: next.purpose,
            checks: self.facts.checks(&fields.draft(), about, sender),
            fields,
            page_text: self.opening.page_text.clone(),
            consent_region: self.opening.consent_region,
        };
        let added = messages::add(cx, txn, opened.id, new).await?;
        let added = added.ok_or_else(|| conflict(OPEN_MESSAGE))?;
        Ok(messages::view(added, label_of(&self.prospect)))
    }
}

/// Prepare a follow-up
///
/// Opens a follow-up draft once one is due: the thread is sent, fewer follow-ups than the limit went out, and the delay
/// passed since the last message. It keeps the thread's recipient, page and subject with Re:, and is written, approved,
/// handed over and recorded as sent like any pitch. Asking again returns the open follow-up. Refused, with the next
/// step, when none is due or another message to the prospect is open.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/outreach/{threadId}/follow-up",
    operation_id = "prepareFollowUp",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("threadId" = Uuid, Path, description = "The thread.")
    ),
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn prepare_follow_up(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, thread_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<PitchView>> {
    let opened = open(&cx, &caller, id).await?;
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let taken = Taken::take(&txn, &opened, facts, thread_id).await?;
    if let Some(open) = taken.standing(&txn, PitchPurpose::FollowUp).await? {
        return Ok(Json(open));
    }
    let settings = settings::follow_ups(taken.settings.as_ref());
    let timing = store::timing(&taken.row);
    if let Some(refusal) = follow_up_refusal(&timing, settings, cx.now()) {
        return Err(conflict(refusal).into());
    }
    let next = taken.in_thread(PitchPurpose::FollowUp);
    let draft = taken.draft(&cx, &txn, &opened, next).await?;
    txn.commit().await?;
    Ok(Json(draft))
}

/// Prepare an answer to a reply
///
/// Opens an answer draft for a thread in replied, with the thread's recipient, page and subject with Re:. A thread in
/// needs-you is refused: its reply asks for something only the person decides, so they answer it themselves. Asking
/// again returns the open answer.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/outreach/{threadId}/reply-draft",
    operation_id = "draftOutreachReply",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("threadId" = Uuid, Path, description = "The thread.")
    ),
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn draft_outreach_reply(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, thread_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<PitchView>> {
    let opened = open(&cx, &caller, id).await?;
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let taken = Taken::take(&txn, &opened, facts, thread_id).await?;
    if let Some(refusal) = answer_refusal(taken.row.state) {
        return Err(conflict(refusal).into());
    }
    if let Some(open) = taken.standing(&txn, PitchPurpose::Answer).await? {
        return Ok(Json(open));
    }
    let next = taken.in_thread(PitchPurpose::Answer);
    let draft = taken.draft(&cx, &txn, &opened, next).await?;
    txn.commit().await?;
    Ok(Json(draft))
}

/// Redirect a thread to another address
///
/// When a reply gives another person to write to, the person confirms the address. The thread becomes redirected, and a
/// new pitch draft to that address opens for the same prospect; sent, it starts a new thread.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/outreach/{threadId}/redirect",
    operation_id = "redirectOutreachThread",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("threadId" = Uuid, Path, description = "The thread.")
    ),
    request_body = RedirectInput,
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn redirect_outreach_thread(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, thread_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<RedirectInput>,
) -> ApiResult<Json<PitchView>> {
    input.check()?;
    let opened = open(&cx, &caller, id).await?;
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let taken = Taken::take(&txn, &opened, facts, thread_id).await?;
    if let Some(refusal) = redirect_refusal(taken.row.state) {
        return Err(conflict(refusal).into());
    }
    if taken.prospect.state != ProspectState::Shortlisted {
        return Err(conflict(SHORTLIST_FIRST).into());
    }
    let next = Next {
        purpose: PitchPurpose::Pitch,
        thread: None,
        recipient: Some(input.recipient.to_lowercase()),
        recipient_name: input.recipient_name,
        subject: String::new(),
    };
    let draft = taken.draft(&cx, &txn, &opened, next).await?;
    let over = thread::ActiveModel {
        state: Set(ThreadState::Redirected),
        ..Default::default()
    };
    store::change(&cx, &txn, &taken.row, over).await?;
    txn.commit().await?;
    Ok(Json(draft))
}
