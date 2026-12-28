// SPDX-License-Identifier: Apache-2.0
//! From a written pitch to one that went out. A person approves one exact text, named by its hash; the hand-off gives
//! only that text; and the person says when they sent it. Pinler sends nothing itself.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Deserialize;
use serde_json::Value;
use utoipa::ToSchema;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{
    Array, ArrayBuilder, KnownFormat, Object, ObjectBuilder, SchemaFormat, Type,
};
use uuid::Uuid;

use super::pitch_views::{BatchView, HandoffView, PassedView};
use super::pitches::{conflict, no_pitch};
use super::prospects::no_prospect;
use super::sender::BLANK;
use super::{Opened, open};
use crate::domain::pitches::batch::batch_approval;
use crate::domain::pitches::checks::blocking;
use crate::domain::pitches::kinds::{PitchState, SendRoute};
use crate::domain::pitches::refusals::closed_message;
use crate::domain::pitches::sentences::REAPPROVE;
use crate::domain::pitches::view::PitchView;
use crate::pitches::facts::{Facts, quotable};
use crate::pitches::version::{Held, checked, sent};
use crate::pitches::{self as store, fields_of, label_of, view};
use crate::tables::{pitch, prospect, settings as settings_table};
use crate::threads::unwanted;
use crate::{prospects, settings};

const CHANGED_SINCE_READ: &str =
    "The pitch changed since you read it. Read it again and approve what you read.";
const NOT_APPROVED: &str = "Approve the pitch first. The hand-off gives only approved text.";
const SENT_ANOTHER: &str =
    "This pitch was already recorded as sent, with another version of the text.";
const APPROVE_BEFORE: &str = "Approve the pitch before you record it as sent.";
const ANOTHER_VERSION: &str = "The approved text is not the version you name. Read the hand-off again and record only the text you sent.";
const NOTE: &str = "Keep the note under 300 characters.";
const HASH: &str = "^[a-f0-9]{64}$";
/// The most pitches one approval names.
const MOST_AT_ONCE: usize = 50;

pub(crate) fn approve_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("approve_pitch"))
        .description("Approve exactly the version read, by its content hash, once no blocking check is left. Show the person the full text with its footer and checks first, and approve only on their yes to that text. A program with a key is always refused: the person then approves the pitch in Pinler.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .a_person_decides(of_message(
            "Approves this message to this recipient exactly as it stands here. Approving sends nothing.",
        ))
}

/// A decision on one message, which the person sees whole. Everything its hash covers is shown.
fn of_message(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_pitch"))
        .shows("For the page", "prospect.address")
        .shows("Recipient", "recipient")
        .shows("Subject", "subject")
        .shows("Message", "body")
        .shows("Footer", "footer")
        .shows("Proposed page", "targetUrl")
        .shows("Checks", "checks[].message")
        .shows("Last message to this site", "siteWrittenAt")
        .version("contentHash")
}

pub(crate) fn approve_several_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("approve_pitches"))
        .description("Approve several pitches at once, each exactly in the version read, by its content hash. Show the person every full text with its footer and checks first, and approve only on their yes to those texts. A pitch that changed, is closed or still has a blocking check is skipped with the reason. A program with a key is always refused: the person then approves the pitches in Pinler.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .a_person_decides(of_several())
}

/// A decision on several messages. The chat shows one record with a step, and the ids of the others would say nothing, so
/// this shows the list itself, which is no value. The chat then refuses the step whatever stands in the call, and leads
/// to the page that has every text in full.
fn of_several() -> Decision {
    Decision::new("Approves several messages at once. Approving sends nothing.")
        .shows("Messages", "input.pitches")
}

pub(crate) fn handoff_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_pitch_handoff"))
        .description("Get the approved pitch to send: the recipient, subject and full text, and a mailto address when the whole text fits in one. Pinler sends nothing. Send it only on the person's yes, from their own mail app or your own mail tool, then record it with record_pitch_sent.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn sent_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("record_pitch_sent"))
        .description("Record that the approved pitch was sent, and how: from the mail app, copied, or by an agent. Pass the content hash of the hand-off that was sent; another hash is refused.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("note", BLANK)
        .a_person_decides(
            of_message("Records that this message was sent to this recipient. Pinler follows its thread from then on.")
                .shows("Sent with", "input.via")
                .shows("Note", "input.note"),
        )
}

/// The version of a pitch the person read.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PitchApproveInput)]
pub(crate) struct ApproveInput {
    #[schema(pattern = "^[a-f0-9]{64}$")]
    content_hash: String,
}

/// The versions of several pitches the person read.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PitchBatchApproveInput)]
pub(crate) struct ApproveSeveralInput {
    #[schema(schema_with = approvals_asked)]
    pitches: Vec<Value>,
}

/// Each entry is looked at on its own, so one that names nothing is skipped with the reason and the others are approved.
fn approvals_asked() -> Array {
    let text = || ObjectBuilder::new().schema_type(Type::String);
    let id = text().format(Some(SchemaFormat::KnownFormat(KnownFormat::Uuid)));
    let hash = text().pattern(Some(HASH));
    let entry: Object = ObjectBuilder::new()
        .property("pitchId", id)
        .required("pitchId")
        .property("contentHash", hash)
        .required("contentHash")
        .extensions(Some(Extensions::from_iter([("x-as-sent", true)])))
        .build();
    ArrayBuilder::new()
        .items(entry)
        .min_items(Some(1))
        .max_items(Some(MOST_AT_ONCE))
        .build()
}

/// The message that went out, and how.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PitchSentInput)]
pub(crate) struct SentInput {
    /// Content hash of the approved version that was sent, as the hand-off gives it.
    #[schema(pattern = "^[a-f0-9]{64}$")]
    content_hash: String,
    #[schema(inline)]
    via: SendRoute,
    #[schema(max_length = 300, extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true)), ("x-message" = json!(NOTE))))]
    note: Option<String>,
}

/// A pitch with its prospect, both held, and the settings of the project.
pub(super) struct Taken {
    pub(super) row: pitch::Model,
    pub(super) prospect: prospect::Model,
    settings: Option<settings_table::Model>,
}

impl Taken {
    pub(super) async fn take(txn: &TenantTxn, opened: &Opened, id: Uuid) -> ApiResult<Self> {
        let row = store::find(txn, opened.id, id).await?;
        let row = row.ok_or_else(no_pitch)?;
        let prospect = prospects::hold(txn, opened.id, row.prospect_id).await?;
        let prospect = prospect.ok_or_else(no_prospect)?;
        let row = store::hold(txn, opened.id, id).await?;
        let row = row.ok_or_else(no_pitch)?;
        let settings = settings::find(txn, opened.id).await?;
        Ok(Self {
            row,
            prospect,
            settings,
        })
    }

    /// A pitch goes out only while its page is shortlisted and its site is not blocked.
    pub(super) fn refuse_unpitchable(&self) -> Result<(), Problem> {
        refuse_unpitchable(&self.prospect, self.settings.as_ref())
    }
}

fn refuse_unpitchable(
    prospect: &prospect::Model,
    settings: Option<&settings_table::Model>,
) -> Result<(), Problem> {
    match store::refusal(prospect, settings) {
        Some(refusal) => Err(conflict(refusal)),
        None => Ok(()),
    }
}

/// A follow-up goes out only while they have not answered, and an answer not once they declined.
async fn refuse_unwanted(txn: &TenantTxn, row: &pitch::Model) -> ApiResult<()> {
    match unwanted(txn, row).await? {
        Some(refusal) => Err(conflict(refusal).into()),
        None => Ok(()),
    }
}

/// Approves exactly the version that was read. The checks run again first, against the profile and the sender of today.
async fn approve(
    cx: &ModuleContext,
    opened: &Opened,
    facts: &Facts,
    id: Uuid,
    content_hash: &str,
) -> ApiResult<PitchView> {
    let txn = cx.txn(&opened.scope).await?;
    let taken = Taken::take(&txn, opened, id).await?;
    let (row, page) = (&taken.row, label_of(&taken.prospect));
    if !row.state.is_open() {
        return Err(conflict(closed_message(row.state)).into());
    }
    taken.refuse_unpitchable()?;
    refuse_unwanted(&txn, row).await?;
    if row.approved_hash.as_deref() == Some(content_hash) {
        return Ok(view(taken.row, page));
    }
    if row.content_hash != content_hash {
        return Err(conflict(CHANGED_SINCE_READ).into());
    }
    let quotable = quotable(&txn, row).await?;
    let held = Held {
        row,
        page: &page,
        facts,
        sender: settings::sender(taken.settings.as_ref()),
        quotable: quotable.as_deref(),
    };
    let checks = held.checks(&fields_of(row));
    let blocking = blocking(&checks.0).into_iter();
    let problems: Vec<String> = blocking.map(|check| check.message.clone()).collect();
    let approves = problems.is_empty();
    let kept = checked(cx, &txn, row, checks, approves).await?;
    txn.commit().await?;
    if !approves {
        let problems = problems.join(" ");
        return Err(conflict(format!("Fix these first: {problems}")).into());
    }
    Ok(view(kept, page))
}

/// Approve a pitch
///
/// Approves exactly the version read, named by its content hash, once no blocking check is left: quotes on the page, a
/// link to the product, no offer of money, a sender.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/pitches/{pitchId}/approve",
    operation_id = "approvePitch",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pitchId" = Uuid, Path, description = "The pitch.")
    ),
    request_body = ApproveInput,
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn approve_pitch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pitch_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<ApproveInput>,
) -> ApiResult<Json<PitchView>> {
    let opened = open(&cx, &caller, id).await?;
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let approved = approve(&cx, &opened, &facts, pitch_id, &input.content_hash).await?;
    Ok(Json(approved))
}

/// Approve several pitches at once
///
/// Approves each pitch exactly in the version read, named by its content hash, with the same checks as one approval. A
/// pitch that changed, is closed or still has a blocking check is skipped with the reason, and the others are approved.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/pitches/approve",
    operation_id = "approvePitches",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ApproveSeveralInput,
    responses((status = 200, description = "Successful response.", body = BatchView))
)]
pub(crate) async fn approve_pitches(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<ApproveSeveralInput>,
) -> ApiResult<Json<BatchView>> {
    let opened = open(&cx, &caller, id).await?;
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let mut approved = Vec::new();
    let mut skipped = Vec::new();
    for (index, entry) in input.pitches.iter().enumerate() {
        let entry = match batch_approval(entry) {
            Ok(entry) => entry,
            Err(passed) => {
                skipped.push(PassedView {
                    index,
                    pitch_id: passed.written.map(str::to_owned),
                    reason: passed.reason.to_owned(),
                });
                continue;
            }
        };
        match approve(&cx, &opened, &facts, entry.pitch, entry.content_hash).await {
            Ok(pitch) => approved.push(pitch),
            Err(refused) if refused.problem.status < 500 => skipped.push(PassedView {
                index,
                pitch_id: Some(entry.written.to_owned()),
                reason: refused.problem.message.clone(),
            }),
            Err(failed) => return Err(failed),
        }
    }
    Ok(Json(BatchView::new(approved, skipped)))
}

/// Get the approved pitch to send
///
/// The recipient, subject and full text of the approved pitch, and a mailto address when the whole text fits in one.
/// Pinler sends nothing: the person sends it from their own mail app.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/pitches/{pitchId}/handoff",
    operation_id = "getPitchHandoff",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pitchId" = Uuid, Path, description = "The pitch.")
    ),
    responses((status = 200, description = "Successful response.", body = HandoffView))
)]
pub(crate) async fn get_pitch_handoff(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pitch_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<HandoffView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = store::find(&txn, opened.id, pitch_id).await?;
    let row = row.ok_or_else(no_pitch)?;
    if !matches!(row.state, PitchState::Approved | PitchState::Sent) {
        return Err(conflict(NOT_APPROVED).into());
    }
    if row.approved_hash.as_ref() != Some(&row.content_hash) {
        return Err(conflict(REAPPROVE).into());
    }
    // A sent pitch keeps showing the text that went out.
    if row.state == PitchState::Approved {
        let prospect = prospects::find(&txn, opened.id, row.prospect_id).await?;
        let prospect = prospect.ok_or_else(no_prospect)?;
        let settings = settings::find(&txn, opened.id).await?;
        refuse_unpitchable(&prospect, settings.as_ref())?;
        refuse_unwanted(&txn, &row).await?;
    }
    txn.rollback().await?;
    let message = fields_of(&row).draft().handoff();
    Ok(Json(HandoffView::of(row, message)))
}

/// Record a pitch as sent
///
/// Records that the person sent the approved pitch, and how, naming the content hash of the version sent. A hash other
/// than the approved one is refused, so a text approved after the hand-off was read is never recorded as sent. A first
/// pitch opens its outreach thread; a follow-up or an answer moves its thread back to sent, unless they answered the
/// follow-up or declined before it was recorded.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/pitches/{pitchId}/sent",
    operation_id = "recordPitchSent",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pitchId" = Uuid, Path, description = "The pitch.")
    ),
    request_body = SentInput,
    responses((status = 200, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn record_pitch_sent(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pitch_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<SentInput>,
) -> ApiResult<Json<PitchView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let taken = Taken::take(&txn, &opened, pitch_id).await?;
    let (row, page) = (&taken.row, label_of(&taken.prospect));
    let names_approved = row.approved_hash.as_ref() == Some(&input.content_hash);
    if row.state == PitchState::Sent {
        // The same record a second time changes nothing and counts nothing again.
        if names_approved {
            return Ok(Json(view(taken.row, page)));
        }
        return Err(conflict(SENT_ANOTHER).into());
    }
    if row.state != PitchState::Approved {
        return Err(conflict(APPROVE_BEFORE).into());
    }
    if row.approved_hash.as_ref() != Some(&row.content_hash) {
        return Err(conflict(REAPPROVE).into());
    }
    if !names_approved {
        return Err(conflict(ANOTHER_VERSION).into());
    }
    taken.refuse_unpitchable()?;
    let recorded = sent(&cx, &txn, row, input.via, input.note).await?;
    txn.commit().await?;
    Ok(Json(view(recorded, page)))
}
