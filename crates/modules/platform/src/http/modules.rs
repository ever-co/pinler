// SPDX-License-Identifier: Apache-2.0

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::manifest::PartKind;

use crate::change::{part, switch_module as switch};
use crate::views::change::SwitchPart;
use crate::views::part::ModuleView;

/// Lists the modules that run here.
#[utoipa::path(
    get,
    path = "/v1/platform/modules",
    operation_id = "listModules",
    responses((status = 200, body = Vec<ModuleView>))
)]
pub(super) async fn list_modules(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<Vec<ModuleView>>> {
    let parts = cx.parts().list(&caller.scope()).await?;
    let modules = parts.iter();
    let modules = modules.filter(|part| part.manifest.kind == PartKind::Module);
    Ok(Json(modules.map(ModuleView::from).collect()))
}

/// Switches a module on or off for the workspace. Its data stays.
#[utoipa::path(
    patch,
    path = "/v1/platform/modules/{id}",
    operation_id = "switchModule",
    params(("id" = String, Path, description = "The id of the module.")),
    request_body = SwitchPart,
    responses((status = 200, body = ModuleView))
)]
pub(super) async fn switch_module(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<SwitchPart>,
) -> ApiResult<Json<ModuleView>> {
    let scope = caller.scope();
    let module = part(&cx, &scope, PartKind::Module, &id).await?;
    switch(&cx, &caller.0, &module, asked.on).await?;
    let module = part(&cx, &scope, PartKind::Module, &id).await?;
    Ok(Json(ModuleView::from(&module)))
}
