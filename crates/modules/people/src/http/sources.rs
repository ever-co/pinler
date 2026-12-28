// SPDX-License-Identifier: Apache-2.0
//! Where a person comes from: one more source, and one that was wrong.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::ContactId;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::input::SourceInput;
use super::people::detail;
use super::views::DetailView;
use super::{named, open, who};

pub(crate) fn add_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("add_person_source"))
        .changes(named::person("Notes one more source of this person. What may be sent to them follows from it."))
        .description("Note one more source of a person: how they are known and where from. Unless gaveAddress is false it counts as the source of their address. Never guess a source.")
        .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn strike_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("strike_person_source"))
        .description("Strike a source that was wrong, with the reason. It stays readable, and nothing follows from it any more, so writing to the person may no longer be allowed.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// One more source of a person.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = MorePersonSource)]
pub(crate) struct MoreInput {
    source: SourceInput,
    /// Whether the address of the person is from there. Yes when left out and they have one.
    #[schema(required = false)]
    gave_address: Option<bool>,
}

/// Why a source is wrong.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = WrongPersonSource)]
pub(crate) struct WrongInput {
    /// What was wrong with it, up to 500 characters. Everybody who sees the person reads it.
    why: String,
}

/// Add a source to a person
///
/// Notes how a person is known and where from. The same source given twice within a minute is one.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/{personId}/sources",
    operation_id = "addPersonSource",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    request_body = MoreInput,
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn add_person_source(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Body(input): Body<MoreInput>,
) -> ApiResult<Json<DetailView>> {
    let actor = who(&caller)?;
    let source = input.source.source(cx.now())?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let person = ContactId(person);
    let added = people.add_source(person, source, input.gave_address, actor);
    added.await?;
    let detail = detail(&people, person).await?;
    opened.txn.commit().await?;
    Ok(Json(detail))
}

/// Strike a source
///
/// A source is never edited. A wrong one is struck with a reason and stays readable, and from then on nothing follows
/// from it.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/sources/{sourceId}/strike",
    operation_id = "strikePersonSource",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("sourceId" = Uuid, Path, description = "The source.")
    ),
    request_body = WrongInput,
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn strike_person_source(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, source)): Path<(Uuid, Uuid)>,
    Body(input): Body<WrongInput>,
) -> ApiResult<Json<DetailView>> {
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let person = people.strike(source, &input.why).await?;
    let detail = detail(&people, person).await?;
    opened.txn.commit().await?;
    Ok(Json(detail))
}
