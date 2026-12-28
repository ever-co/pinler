// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::{Permits, SignedIn};
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::{AgentTool, ModuleContext};

use crate::views::seam::InstallationView;
use crate::views::tool::ToolView;

/// Lists what runs here, what fills each contract, and what does nothing and why.
#[utoipa::path(
    get,
    path = "/v1/platform/seams",
    operation_id = "listSeams",
    responses((status = 200, body = InstallationView))
)]
pub(super) async fn list_seams(
    State(cx): State<ModuleContext>,
    _: SignedIn,
) -> Json<InstallationView> {
    Json(InstallationView::from(&cx.parts().installed().report))
}

/// Lists the agent tools this caller may use, of the modules that are on.
#[utoipa::path(
    get,
    path = "/v1/platform/tools",
    operation_id = "listTools",
    responses((status = 200, body = Vec<ToolView>))
)]
pub(super) async fn list_tools(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    permits: Permits,
) -> ApiResult<Json<Vec<ToolView>>> {
    let installed = cx.parts().installed();
    let parts = cx.parts().list(&caller.scope()).await?;
    let on: BTreeSet<&str> = parts
        .iter()
        .filter(|part| part.on)
        .map(|part| part.manifest.id.as_str())
        .collect();
    let usable = |tool: &&AgentTool| {
        let allowed = permits.may_call(&tool.access, tool.changes(), Some(&caller.0));
        on.contains(tool.module.as_str()) && allowed.is_ok()
    };
    let tools = installed.tools.iter().filter(usable);
    Ok(Json(tools.map(ToolView::from).collect()))
}
