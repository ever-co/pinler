// SPDX-License-Identifier: Apache-2.0
//! The personas of a project: listed, added and written anew. A prompt is asked as one of them.

use axum::Json;
use axum::extract::State;
use ever_pinler_answer_text::keys::name_key;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, open};
use crate::domain::personas::{self, Traits};
use crate::store::engines::Writer;
use crate::store::personas::personas_of;
use crate::tables::setup::persona;

const NO_SUCH_PERSONA: &str = "This project has no such persona.";

/// A buyer the prompts of a project can be asked as.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersonaView {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    /// What the buyer does.
    pub(crate) role: Option<String>,
    /// What the buyer looks for.
    pub(crate) need: Option<String>,
    /// What the buyer may spend.
    pub(crate) budget: Option<String>,
    /// Where the buyer is.
    pub(crate) place: Option<String>,
}

/// The personas of a project, the oldest first.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersonasView {
    pub(crate) personas: Vec<PersonaView>,
}

/// A persona as a person writes it. With an id, the persona of that id is written anew; without, one is added.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PersonaInput {
    #[serde(default)]
    pub(crate) id: Option<Uuid>,
    /// At most 160 characters, one name once per project.
    pub(crate) name: String,
    /// Each trait at most 300 characters.
    #[serde(default)]
    pub(crate) role: Option<String>,
    #[serde(default)]
    pub(crate) need: Option<String>,
    #[serde(default)]
    pub(crate) budget: Option<String>,
    #[serde(default)]
    pub(crate) place: Option<String>,
}

impl From<persona::Model> for PersonaView {
    fn from(row: persona::Model) -> Self {
        Self {
            id: row.id,
            name: row.name,
            role: row.role,
            need: row.need,
            budget: row.budget,
            place: row.place,
        }
    }
}

pub(crate) fn list_personas_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_personas"))
        .description("List the personas of a project for answer-engine visibility: the buyers its prompts can be asked as, each with what they do, need, spend and where.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_persona_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("save_persona"))
        .changes(super::shown::persona_saved("Saves this persona as it stands here."))
        .no_outside_text()
        .description("Add a persona to a project, or with its id write one anew: a name used once per project, and what the buyer does, needs, spends and where.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// List the personas of a project
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/personas",
    operation_id = "listPersonas",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The personas, the oldest first.", body = PersonasView))
)]
pub(crate) async fn list_personas(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PersonasView>> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let rows = personas_of(&txn, project).await?;
    let personas = rows.into_iter().map(PersonaView::from).collect();
    Ok(Json(PersonasView { personas }))
}

/// Add a persona to a project, or write one anew
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/personas",
    operation_id = "savePersona",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = PersonaInput,
    responses(
        (status = 200, description = "The persona as saved.", body = PersonaView),
        (status = 404, description = "The project has no persona of this id."),
        (status = 409, description = "The project has a persona with this name already.")
    )
)]
pub(crate) async fn save_persona(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<PersonaInput>,
) -> ApiResult<Json<PersonaView>> {
    let traits = Traits {
        role: input.role,
        need: input.need,
        budget: input.budget,
        place: input.place,
    };
    let written = personas::written(&input.name, &traits)?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let others = personas_of(&txn, project).await?;
    let taken = others
        .iter()
        .filter(|row| Some(row.id) != input.id)
        .any(|row| name_key(&row.name) == written.key);
    if taken {
        return Err(personas::already_saved().into());
    }
    let writer = Writer {
        txn: &txn,
        ids: cx.ids(),
        now: cx.now(),
        project,
    };
    let saved = match input.id {
        Some(persona) => writer.change_persona(persona, written).await?,
        None => Some(writer.add_persona(written).await?),
    };
    let saved = saved.ok_or_else(|| Problem::not_found(NO_SUCH_PERSONA))?;
    txn.commit().await?;
    Ok(Json(PersonaView::from(saved)))
}
