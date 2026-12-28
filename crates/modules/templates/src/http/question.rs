// SPDX-License-Identifier: Apache-2.0
//! Taking back the question for a yes to saved versions.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_turns_api::HowClosed;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::items::{Found, own};
use super::refusals::not_waiting;
use super::versions::{SavedVersions, Standing};
use super::who::Names;
use crate::{texts, turn, versions};

/// The versions nobody should be asked for any more.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = StopAskingInput)]
pub(super) struct StopAsking {
    /// Versions that wait for approval, such as those that a save named in `asked`.
    #[schema(min_items = 1, max_items = 20)]
    versions: Vec<Uuid>,
}

/// Ask no more for approval of saved versions
///
/// The versions stay in the history, and what is in use stays in use. Nobody is asked for them again before somebody saves
/// the text as a version once more. A version that waited before one of these does not wait again. One that waits no more, such
/// as one that a person approved meanwhile, stays as it is.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/templates/{templateId}/stop-asking",
    operation_id = "stopAskingForTemplateApproval",
    tag = "Templates",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("templateId" = Uuid, Path, description = "The template."),
    ),
    request_body = StopAsking,
    responses((status = 200, description = "The versions that waited until now.", body = SavedVersions))
)]
pub(super) async fn stop_asking_for_template_approval(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, template)): Path<(Uuid, Uuid)>,
    Body(input): Body<StopAsking>,
) -> ApiResult<Json<SavedVersions>> {
    let Found { txn, row, .. } = own(&cx, &caller, id, template).await?;
    let taken = versions::take_back_question(&txn, &row, &input.versions).await?;
    if taken.is_empty() {
        return Err(not_waiting().into());
    }
    turn::follow(&cx, &txn, &caller, &[row.id], Some(HowClosed::Gone)).await?;
    let ids: Vec<Uuid> = taken.iter().map(|version| version.id).collect();
    let said = versions::last_words(&txn, &ids).await?;
    let in_use = texts::in_use(&txn, row.id).await?;
    txn.commit().await?;
    let standing = Standing::new(in_use, said);
    let names = Names::of(&cx, &caller, &standing.people(&taken)).await;
    let taken = taken.into_iter().map(|one| standing.view(one, &names));
    Ok(Json(SavedVersions {
        versions: taken.collect(),
    }))
}
