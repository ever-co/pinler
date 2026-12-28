// SPDX-License-Identifier: Apache-2.0
//! Who the pitches of a project are from. The footer of every open pitch follows it.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::open;
use super::pitch_views::SenderSavedView;
use crate::domain::pitches::fields::Fields;
use crate::domain::pitches::message::{Sender, footer_text};
use crate::domain::pitches::sentences::DEFAULT_OPT_OUT;
use crate::domain::pitches::view::SenderView;
use crate::pitches::facts::{Facts, quotable};
use crate::pitches::version::{Held, save};
use crate::pitches::{fields_of, hold_open, labels};
use crate::settings;

const NAME: &str = "Give the sender's name in up to 120 characters.";
const POSTAL_ADDRESS: &str = "Keep the postal address under 300 characters.";
const OPT_OUT: &str = "Keep the opt-out line under 300 characters.";
/// Why a tool does not refuse a text with nothing in it first.
pub(super) const BLANK: &str = "The operation takes a text with nothing in it for none, so the tool no longer refuses one first.";

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_outreach_sender"))
        .no_outside_text()
        .description("Read who pitches are from: the name, company, postal address and opt-out line that make the footer of every pitch, and the opt-out line Pinler suggests.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("save_outreach_sender"))
        .no_outside_text()
        .description("Save who pitches are from, with the person's own details only. Every draft or approved pitch gets the new footer and goes back to draft, so the person approves it again.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("company", BLANK)
        .differs("postalAddress", BLANK)
        .differs("optOut", BLANK)
}

/// Who pitches are from.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = OutreachSenderInput)]
pub(crate) struct SenderInput {
    #[schema(min_length = 1, max_length = 120, extensions(("x-trim" = json!(true)), ("x-message" = json!(NAME))))]
    name: String,
    #[schema(max_length = 120, extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true))))]
    company: Option<String>,
    #[schema(max_length = 300, extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true)), ("x-message" = json!(POSTAL_ADDRESS))))]
    postal_address: Option<String>,
    #[schema(max_length = 300, extensions(("x-trim" = json!(true)), ("x-blank-is-null" = json!(true)), ("x-message" = json!(OPT_OUT))))]
    opt_out: Option<String>,
}

/// Read who pitches are from
///
/// The sender that makes the footer of every pitch, and the opt-out line Pinler suggests. Sender null means none was saved.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/outreach/sender",
    operation_id = "getOutreachSender",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = SenderView))
)]
pub(crate) async fn get_outreach_sender(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SenderView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = settings::find(&txn, opened.id).await?;
    txn.rollback().await?;
    Ok(Json(SenderView::new(
        settings::sender(row.as_ref()).cloned(),
    )))
}

/// Save who pitches are from
///
/// Saves the name, company, postal address and opt-out line. Every draft or approved pitch gets the new footer and goes
/// back to draft, so it is approved again.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/outreach/sender",
    operation_id = "saveOutreachSender",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SenderInput,
    responses((status = 200, description = "Successful response.", body = SenderSavedView))
)]
pub(crate) async fn save_outreach_sender(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SenderInput>,
) -> ApiResult<Json<SenderSavedView>> {
    let opened = open(&cx, &caller, id).await?;
    let facts = Facts::read(&cx, &opened.scope, &opened.call, &opened.project).await?;
    let sender = Sender {
        name: input.name,
        company: input.company,
        postal_address: input.postal_address,
        opt_out: input.opt_out,
    };
    let footer = footer_text(Some(&sender));
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    settings::save_sender(&txn, &held, sender.clone(), cx.now()).await?;
    let mut open = hold_open(&txn, opened.id).await?;
    open.retain(|row| row.footer != footer);
    let pages = labels(&txn, open.iter().map(|row| row.prospect_id)).await?;
    let mut pitches_updated = 0;
    for row in &open {
        let Some(page) = pages.get(&row.prospect_id) else {
            continue;
        };
        let quotable = quotable(&txn, row).await?;
        let held = Held {
            row,
            page,
            facts: &facts,
            sender: Some(&sender),
            quotable: quotable.as_deref(),
        };
        let next = Fields {
            footer: footer.clone(),
            ..fields_of(row)
        };
        save(&cx, &opened.call, &txn, held, next, row.origin).await?;
        pitches_updated += 1;
    }
    txn.commit().await?;
    Ok(Json(SenderSavedView {
        sender,
        default_opt_out: DEFAULT_OPT_OUT,
        pitches_updated,
    }))
}
