// SPDX-License-Identifier: Apache-2.0
//! What the module spent: the model calls of a day, from the module's own ledger.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::Date;
use time::macros::format_description;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::store::calls::{KindTotal, day_totals};
use crate::tables::kinds::CallKind;

/// Which day.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct CostQuery {
    /// A day in UTC as `YYYY-MM-DD`; today when empty.
    #[serde(default)]
    pub(crate) day: Option<String>,
}

/// The model calls of one kind.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CallsView {
    /// `setup`, `suggest`, `translate`, `opportunities`, `judge` or `label`.
    pub(crate) kind: String,
    pub(crate) calls: i64,
    pub(crate) input_tokens: i64,
    pub(crate) output_tokens: i64,
    /// In millionths of a US dollar, for the calls whose price is known.
    pub(crate) price_micros: i64,
}

/// What a project spent on a day.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CostView {
    pub(crate) day: String,
    /// Every kind together.
    pub(crate) total: CallsView,
    pub(crate) by_kind: Vec<CallsView>,
}

const fn kind_name(kind: CallKind) -> &'static str {
    match kind {
        CallKind::Setup => "setup",
        CallKind::Suggest => "suggest",
        CallKind::Translate => "translate",
        CallKind::Opportunities => "opportunities",
        CallKind::Judge => "judge",
        CallKind::Label => "label",
    }
}

impl From<KindTotal> for CallsView {
    fn from(total: KindTotal) -> Self {
        Self {
            kind: kind_name(total.kind).to_owned(),
            calls: total.calls,
            input_tokens: total.input_tokens.unwrap_or(0),
            output_tokens: total.output_tokens.unwrap_or(0),
            price_micros: total.price_micros.unwrap_or(0),
        }
    }
}

pub(crate) fn get_cost_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_cost"))
        .no_outside_text()
        .description("Read the model calls a project made on a day for answer-engine visibility: calls, tokens and price, by kind.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Read what a project spent on a day
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/cost",
    operation_id = "getVisibilityCost",
    params(("id" = Uuid, Path, description = "The project."), CostQuery),
    responses((status = 200, description = "The model calls of the day.", body = CostView))
)]
pub(crate) async fn get_visibility_cost(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<CostQuery>,
) -> ApiResult<Json<CostView>> {
    let day = match query.day.as_deref() {
        Some(written) => Date::parse(written, format_description!("[year]-[month]-[day]"))
            .map_err(|_| Problem::new(422, "invalid_day", "Give the day as YYYY-MM-DD."))?,
        None => day_of(cx.now()),
    };
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let by_kind: Vec<CallsView> = day_totals(&txn, project, day)
        .await?
        .into_iter()
        .map(CallsView::from)
        .collect();
    let total = CallsView {
        kind: "all".to_owned(),
        calls: by_kind.iter().map(|one| one.calls).sum(),
        input_tokens: by_kind.iter().map(|one| one.input_tokens).sum(),
        output_tokens: by_kind.iter().map(|one| one.output_tokens).sum(),
        price_micros: by_kind.iter().map(|one| one.price_micros).sum(),
    };
    Ok(Json(CostView {
        day: day.to_string(),
        total,
        by_kind,
    }))
}
