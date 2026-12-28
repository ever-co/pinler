// SPDX-License-Identifier: Apache-2.0
//! What this module asks the modules beside it. An answer that is still right without one, such as a list without the
//! name from the product profile, is given without it. One that would be wrong is refused, or says what it could not read.

use std::sync::Arc;

use ever_pinler_core::contract::{Call, Contract};
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_model_api::{ModelChat, ModelClient};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_submissions_api::{ProductProfile, Submissions};

const NO_WRITER: &str = "Writing model was not found.";

/// A service of another module, or why this workspace has none now.
pub(crate) async fn beside<C>(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> ApiResult<Result<Arc<C>, Unavailable>>
where
    C: Contract + ?Sized,
{
    match cx.service::<C>(scope).await {
        Err(Unavailable::Failed(why)) => Err(Unavailable::Failed(why).into()),
        found => Ok(found),
    }
}

/// A service of another module, or nothing where the workspace has none and the answer is right without it.
pub(crate) async fn optional<C>(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> ApiResult<Option<Arc<C>>>
where
    C: Contract + ?Sized,
{
    Ok(beside::<C>(cx, scope).await?.ok())
}

/// The project a job works on. One that is gone is refused as the projects module does it.
pub(crate) async fn project(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    id: ProjectId,
) -> ApiResult<Project> {
    let projects = cx.service::<dyn Projects>(scope).await?;
    Ok(projects.find(call, id).await??)
}

/// The product profile of a project, once a person filled it in.
pub(crate) async fn profile(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
) -> ApiResult<Option<ProductProfile>> {
    let Some(submissions) = optional::<dyn Submissions>(cx, scope).await? else {
        return Ok(None);
    };
    Ok(submissions.find(call, project).await??)
}

/// The writing model of the workspace, with the old sentences when it is not there or not connected.
pub(crate) async fn writer(
    cx: &ModuleContext,
    scope: &TenantScope,
    id: &str,
) -> ApiResult<ModelClient> {
    let no_writer = || Problem::not_found(NO_WRITER);
    let part = PartId::parse(id).map_err(|_| no_writer())?;
    let model = match cx.connected::<dyn ModelChat>(scope, &part).await {
        Ok(model) => model,
        Err(Unavailable::NotConnected) => {
            return Err(not_connected(cx, scope, &part).await.into());
        }
        Err(Unavailable::NotInstalled | Unavailable::SwitchedOff) => return Err(no_writer().into()),
        Err(Unavailable::Failed(why)) => return Err(ApiError::internal(why)),
    };
    ModelClient::new(Ok(model)).map_err(|_| no_writer().into())
}

/// The old sentence names the model the person should connect.
async fn not_connected(cx: &ModuleContext, scope: &TenantScope, part: &PartId) -> Problem {
    let states = cx.plugins::<dyn ModelChat>(scope).await.unwrap_or_default();
    let named = states.into_iter().find(|state| &state.manifest.id == part);
    let sentence = named.map_or_else(
        || ever_pinler_model_api::NOT_CONNECTED.to_owned(),
        |state| format!("Connect {} with an API key first.", state.manifest.title),
    );
    Problem::conflict("writer_not_connected", sentence)
}
