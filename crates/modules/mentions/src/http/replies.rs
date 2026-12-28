// SPDX-License-Identifier: Apache-2.0
//! The replies of a thread: pasted in as they came, read with fixed rules, and deleted with their text.

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use ever_pinler_auth::{InPerson, SignedIn};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path, ThroughTool};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Deserialize;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use utoipa::openapi::{Object, ObjectBuilder, Type};
use uuid::Uuid;

use super::open;
use super::prospects::no_prospect;
use super::threads::{detail, no_thread};
use crate::domain::threads::kinds::ReplyOrigin;
use crate::domain::threads::timing::{moment_of, zoned_moment_of};
use crate::domain::threads::view::ThreadDetailView;
use crate::prospects;
use crate::threads::replies::NewReply;
use crate::threads::{self as store, replies};

const TEXT: &str = "Paste the reply, in up to 20,000 characters.";
const RECEIVED_AT: &str = "Give when the reply arrived as a date and time.";
/// A tool cannot ask the person which zone a time is in, so it has to say it.
const ZONED: &str = "Give when the reply arrived as a date and time with its time zone, such as 2026-12-20T09:30:00Z.";
const NOT_YET: &str = "Give when the reply arrived, which cannot be later than now.";
const NO_REPLY: &str = "This reply is not in this thread.";
/// A reply pasted a few minutes ahead of the clock of the server is taken. A later one is a typing mistake.
const CLOCK_SKEW: Duration = Duration::minutes(5);

pub(crate) fn record_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("record_outreach_reply"))
        .changes(super::shown::thread("Records a reply in this thread."))
        .description("Paste a reply the other side sent, as it came. Pinler reads it with fixed rules: a price or fee, a paid placement, a link back or a guest post moves the thread to needs-you, and the person answers it themselves. Any other reply moves it to replied.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .constant(Member::body("origin"), "agent")
}

pub(crate) fn delete_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("delete_outreach_reply"))
        .changes(super::shown::reply("Deletes this reply."))
        .description("Delete a pasted reply and its text for good, on the person's request. The thread keeps its state.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

fn origin_asked() -> Object {
    let words = ReplyOrigin::ALL.iter().map(|origin| origin.as_str());
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(words))
        .default(Some(json!("person")))
        .description(Some("Who put the reply into its thread."))
        .build()
}

/// A reply the other side sent.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = OutreachReplyInput)]
pub(crate) struct ReplyInput {
    #[schema(min_length = 1, max_length = 20000, extensions(("x-trim" = json!(true)), ("x-message" = json!(TEXT))))]
    text: String,
    #[schema(schema_with = origin_asked, required = false)]
    origin: Option<ReplyOrigin>,
    /// When the reply arrived. Defaults to now.
    #[schema(nullable = false, format = DateTime, extensions(("x-message" = json!(RECEIVED_AT))))]
    received_at: Option<String>,
}

impl ReplyInput {
    /// Refuses a time without a zone from a tool, as the old tool did.
    fn check_zone(&self, tool: bool) -> Result<(), Problem> {
        let asked = self.received_at.as_deref().filter(|_| tool);
        if asked.is_some_and(|asked| zoned_moment_of(asked).is_none()) {
            return Err(Problem::bad_request(ZONED));
        }
        Ok(())
    }

    /// When it arrived, where the person says it.
    pub(super) fn moment(&self) -> Result<Option<OffsetDateTime>, Problem> {
        let asked = self.received_at.as_deref();
        asked
            .map(|asked| moment_of(asked).ok_or_else(|| Problem::bad_request(RECEIVED_AT)))
            .transpose()
    }
}

/// When a reply arrived: as the person says, else now. Nothing arrives tomorrow.
fn arrival(said: Option<OffsetDateTime>, now: OffsetDateTime) -> Result<OffsetDateTime, Problem> {
    let Some(at) = said else {
        return Ok(now);
    };
    if at > now.saturating_add(CLOCK_SKEW) {
        return Err(Problem::bad_request(NOT_YET));
    }
    Ok(at)
}

/// Record a reply in a thread
///
/// Keeps a reply the person or an agent pasted. Fixed rules look for a price or a fee, a sponsored or paid placement, a
/// link back or a link exchange, and a guest post offer. Any of them moves the thread to needs-you with the reasons; an
/// ordinary reply moves it to replied. A reply older than the thread's last message is kept without changing the state.
/// The text stays on the thread only.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/outreach/{threadId}/replies",
    operation_id = "recordOutreachReply",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("threadId" = Uuid, Path, description = "The thread.")
    ),
    request_body = ReplyInput,
    responses((status = 201, description = "Successful response.", body = ThreadDetailView))
)]
pub(crate) async fn record_outreach_reply(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    by: InPerson,
    tool: Option<Extension<ThroughTool>>,
    Path((id, thread_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<ReplyInput>,
) -> ApiResult<(StatusCode, Json<ThreadDetailView>)> {
    input.check_zone(tool.is_some())?;
    let said = input.moment()?;
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let held = store::hold(&txn, opened.id, thread_id).await?;
    let held = held.ok_or_else(no_thread)?;
    let received_at = arrival(said, cx.now())?;
    let page = prospects::find(&txn, opened.id, held.prospect_id).await?;
    let page = page.ok_or_else(no_prospect)?;
    let new = NewReply {
        text: input.text,
        received_at,
        origin: input.origin.unwrap_or(ReplyOrigin::Person),
        in_person: by.0,
    };
    let row = replies::record(&cx, &opened.call, &txn, held, &page.address, new).await?;
    let shown = detail(&cx, &txn, &opened, row).await?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(shown)))
}

/// Delete a pasted reply
///
/// Removes the reply and its text for good. The thread keeps its state and reads its last reply from the ones left.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/outreach/{threadId}/replies/{replyId}",
    operation_id = "deleteOutreachReply",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("threadId" = Uuid, Path, description = "The thread."),
        ("replyId" = Uuid, Path, description = "The reply.")
    ),
    responses((status = 200, description = "Successful response.", body = ThreadDetailView))
)]
pub(crate) async fn delete_outreach_reply(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, thread_id, reply_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<ThreadDetailView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let held = store::hold(&txn, opened.id, thread_id).await?;
    let held = held.ok_or_else(no_thread)?;
    let row = replies::remove(&cx, &txn, &held, reply_id).await?;
    let row = row.ok_or_else(|| Problem::not_found(NO_REPLY))?;
    let shown = detail(&cx, &txn, &opened, row).await?;
    txn.commit().await?;
    Ok(Json(shown))
}
