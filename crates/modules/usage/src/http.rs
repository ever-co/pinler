// SPDX-License-Identifier: Apache-2.0
//! The one operation: what is left of the month.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_usage_api::{MonthView, Usage as _};
use serde::Serialize;
use utoipa::ToSchema;

use crate::service::UsageService;

/// A key of an integration does not read the allowance of its workspace, as in the old API.
pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let readers = AccessRule::signed_in().browser_too();
    let note = ToolNote::new(ToolName::from_static("get_usage"))
        .no_outside_text()
        .description("Read metered research run allowances and reservations.")
        .hints(ToolHints::reads());
    ModuleRouter::new().route(routes!(tenant_usage), OperationPolicy::new(readers, note))
}

/// The month of a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Usage)]
pub(crate) struct UsageView {
    /// The month in UTC.
    #[schema(pattern = "^[0-9]{4}-[0-9]{2}$")]
    month: String,
    /// The metered runs started this month.
    metered_runs: u64,
    /// Monthly budget units reserved by metered runs.
    reserved_units: u64,
    /// The most units of a month, or nothing when the operator set no limit.
    #[schema(required = true)]
    limit: Option<u64>,
    /// What is left of the limit.
    #[schema(required = true)]
    remaining: Option<u64>,
}

impl From<MonthView> for UsageView {
    fn from(view: MonthView) -> Self {
        Self {
            month: view.month,
            metered_runs: view.metered_runs,
            reserved_units: view.reserved_units,
            limit: view.limit,
            remaining: view.remaining,
        }
    }
}

/// Read the current monthly execution allowance
#[utoipa::path(
    get,
    path = "/v1/usage",
    operation_id = "tenantUsage",
    responses((status = 200, description = "Successful response.", body = UsageView))
)]
pub(crate) async fn tenant_usage(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<UsageView>> {
    let call = cx.call(&caller.workspace);
    let month = UsageService(cx.clone()).month(&call, Nothing {}).await?;
    Ok(Json(month.into()))
}
