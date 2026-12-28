// SPDX-License-Identifier: Apache-2.0
//! The markets of a project: where its prompts are asked from, and in which language.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::Project;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, open};
use crate::domain::markets::{Written, markets};
use crate::store::engines::{Writer, markets_of};
use crate::tables::setup::market;

/// A market: a country and a language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MarketView {
    /// Two letters, such as `DE`.
    pub(crate) country: String,
    /// Such as `de` or `pt-BR`.
    pub(crate) language: String,
    /// Prompts without a country of their own are asked from here.
    #[serde(default)]
    pub(crate) is_default: bool,
}

/// The markets of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarketsView {
    /// False while the project has saved none: then its own market is the one.
    pub(crate) saved: bool,
    pub(crate) markets: Vec<MarketView>,
}

/// The markets a person saves.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MarketsInput {
    pub(crate) markets: Vec<MarketView>,
}

impl From<market::Model> for MarketView {
    fn from(row: market::Model) -> Self {
        Self {
            country: row.country,
            language: row.language,
            is_default: row.is_default,
        }
    }
}

/// The markets saved, or the project's own when there are none.
pub(crate) fn markets_or_own(saved: Vec<market::Model>, site: &Project) -> MarketsView {
    if saved.is_empty() {
        let own = MarketView {
            country: site.market.clone(),
            language: site.language.clone(),
            is_default: true,
        };
        return MarketsView {
            saved: false,
            markets: vec![own],
        };
    }
    MarketsView {
        saved: true,
        markets: saved.into_iter().map(MarketView::from).collect(),
    }
}

pub(crate) fn list_markets_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_markets"))
        .no_outside_text()
        .description("List the markets of a project for answer-engine visibility: each a country and a language, one of them the default.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_markets_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("save_markets"))
        .no_outside_text()
        .description("Set the markets of a project: up to 50 countries with a language each. The first is the default unless one is marked.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// List the markets of a project
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/markets",
    operation_id = "listMarkets",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The markets, the default first.", body = MarketsView))
)]
pub(crate) async fn list_markets(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<MarketsView>> {
    let Opened { txn, project, site } = open(&cx, &caller, id).await?;
    let saved = markets_of(&txn, project).await?;
    Ok(Json(markets_or_own(saved, &site)))
}

/// Set the markets of a project
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/visibility/markets",
    operation_id = "saveMarkets",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = MarketsInput,
    responses((status = 200, description = "The markets as saved.", body = MarketsView))
)]
pub(crate) async fn save_markets(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<MarketsInput>,
) -> ApiResult<Json<MarketsView>> {
    let written: Vec<Written> = input
        .markets
        .into_iter()
        .map(|one| Written {
            country: one.country,
            language: one.language,
            is_default: one.is_default,
        })
        .collect();
    let kept =
        markets(&written).map_err(|sentence| Problem::new(422, "invalid_markets", sentence))?;
    let Opened { txn, project, site } = open(&cx, &caller, id).await?;
    let writer = Writer {
        txn: &txn,
        ids: cx.ids(),
        now: cx.now(),
        project,
    };
    writer.save_markets(kept).await?;
    let saved = markets_of(&txn, project).await?;
    txn.commit().await?;
    Ok(Json(markets_or_own(saved, &site)))
}
