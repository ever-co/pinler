// SPDX-License-Identifier: Apache-2.0
//! The cost page: what a project spent in a month, each prompt on each engine at its estimate and at what the suppliers
//! reported, and the model calls of the module's ledger by kind.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::cost::CallsView;
use super::{Opened, open};
use crate::domain::month::Month;
use crate::store::calls::totals_between;
use crate::store::deletions::deleted_spend;
use crate::store::engines::engines_of;
use crate::store::spend::{PairSpend, by_pair, counted, prompt_texts};

/// Which month.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct SpendQuery {
    /// A month in UTC as `YYYY-MM`; this month when empty.
    #[serde(default)]
    pub(crate) month: Option<String>,
}

/// What the samples of one prompt on one engine cost in the month, in millionths of a US dollar.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SpendRowView {
    pub(crate) prompt_id: Uuid,
    pub(crate) prompt: String,
    /// The route of the engine, as the engines of the project name it.
    pub(crate) route: String,
    pub(crate) plugin: String,
    /// The samples asked in the month.
    pub(crate) samples: u64,
    /// What their plugin said before each question.
    pub(crate) estimate_micros: u64,
    /// The samples whose supplier reported a cost.
    pub(crate) reported_samples: u64,
    /// What the suppliers reported for them.
    pub(crate) reported_micros: u64,
    /// What the month counts: the reported cost of each sample where there is one, else its estimate.
    pub(crate) counted_micros: u64,
}

/// What a project spent in a month.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SpendView {
    /// `YYYY-MM`.
    pub(crate) month: String,
    /// Each prompt on each engine, the most counted first.
    pub(crate) rows: Vec<SpendRowView>,
    /// The samples, every row together: what was estimated, what was reported, and what is counted.
    pub(crate) estimate_micros: u64,
    pub(crate) reported_micros: u64,
    pub(crate) samples_micros: u64,
    /// What the samples that were deleted since cost in the month.
    pub(crate) deleted_micros: u64,
    /// The model calls of the month from the ledger of the module, by kind.
    pub(crate) calls: Vec<CallsView>,
    pub(crate) calls_micros: u64,
    /// The samples, the deleted ones included, and the model calls.
    pub(crate) total_micros: u64,
}

pub(crate) fn get_spend_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_spend"))
        .description("Read what a project spent on answer-engine visibility in a month: each prompt on each engine at its estimate and at the cost its suppliers reported, and the model calls by kind.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn row_of(
    pair: PairSpend,
    prompt_id: Uuid,
    prompt: String,
    named: (String, String),
) -> SpendRowView {
    let (route, plugin) = named;
    SpendRowView {
        prompt_id,
        prompt,
        route,
        plugin,
        samples: pair.samples,
        estimate_micros: pair.estimate_micros,
        reported_samples: pair.reported_samples,
        reported_micros: pair.reported_micros,
        counted_micros: pair.counted_micros,
    }
}

/// Read what a project spent in a month
///
/// Each prompt on each engine: the samples asked in the month, what their plugin estimated, what their suppliers
/// reported, and what the month counts. Beside them the model calls of the module's ledger, by kind.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/spend",
    operation_id = "getVisibilitySpend",
    params(("id" = Uuid, Path, description = "The project."), SpendQuery),
    responses(
        (status = 200, description = "What the month cost.", body = SpendView),
        (status = 422, description = "The month is not written as YYYY-MM.")
    )
)]
pub(crate) async fn get_visibility_spend(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<SpendQuery>,
) -> ApiResult<Json<SpendView>> {
    let month = match query.month.as_deref() {
        Some(written) => Month::parse(written)
            .ok_or_else(|| Problem::new(422, "invalid_month", "Give the month as YYYY-MM."))?,
        None => Month::of(cx.now()),
    };
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let pairs = by_pair(&txn, month, Some(project)).await?;
    let texts = prompt_texts(&txn, pairs.keys().map(|(prompt, _)| *prompt)).await?;
    let engines = engines_of(&txn, project).await?;
    let named = |engine: Uuid| {
        let found = engines.iter().find(|one| one.id == engine);
        found.map_or_else(Default::default, |one| {
            (one.engine_key.clone(), one.plugin_id.clone())
        })
    };
    let mut rows: Vec<SpendRowView> = pairs
        .iter()
        .map(|(&(prompt, engine), &pair)| {
            let text = texts.get(&prompt).cloned().unwrap_or_default();
            row_of(pair, prompt, text, named(engine))
        })
        .collect();
    rows.sort_by(|one, other| {
        let most = other.counted_micros.cmp(&one.counted_micros);
        most.then_with(|| one.prompt.cmp(&other.prompt))
            .then_with(|| one.route.cmp(&other.route))
    });
    let calls: Vec<CallsView> = totals_between(&txn, project, month.first(), month.next())
        .await?
        .into_iter()
        .map(CallsView::from)
        .collect();
    let calls_micros = calls
        .iter()
        .map(|one| u64::try_from(one.price_micros).unwrap_or(0))
        .fold(0, u64::saturating_add);
    let sum = |of: fn(&SpendRowView) -> u64| rows.iter().map(of).fold(0, u64::saturating_add);
    let samples_micros = counted(&pairs);
    let deleted_micros = deleted_spend(&txn, month, Some(project)).await?;
    Ok(Json(SpendView {
        month: month.written(),
        estimate_micros: sum(|row| row.estimate_micros),
        reported_micros: sum(|row| row.reported_micros),
        samples_micros,
        deleted_micros,
        rows,
        calls,
        calls_micros,
        total_micros: samples_micros
            .saturating_add(deleted_micros)
            .saturating_add(calls_micros),
    }))
}
