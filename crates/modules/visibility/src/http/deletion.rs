// SPDX-License-Identifier: Apache-2.0
//! Deleting what a project tracked. The brand, its competitors, the personas and the markets stay, so a project starts
//! again without a new set-up. Only an owner deletes, and the audit record keeps who did and how much went.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Opened, open, same_domain};
use crate::deleting;
use crate::tables::work::deletion;

const NOT_CONFIRMED: &str = "Write the domain of the project to delete what it tracked.";
/// The end of the sentence "Sign up to ...".
pub(crate) const FOR_DELETION: &str = "delete what a project tracked";
pub(crate) const NOT_IN_DEMO: &str =
    "The demo keeps what its projects tracked. Open your own workspace to delete yours.";
pub(crate) const NO_TOOL: &str =
    "An owner deletes everything a project tracked in the app. No agent can bring it back.";

/// The confirmation of a deletion.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct DeletionQuery {
    /// The domain of the project, as the project shows it.
    pub(crate) confirm: String,
}

/// A deletion that runs.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeletionView {
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) started_at: OffsetDateTime,
    /// The prompts and the answers there were when it began.
    pub(crate) prompts: u64,
    pub(crate) answers: u64,
}

impl From<deletion::Model> for DeletionView {
    fn from(row: deletion::Model) -> Self {
        Self {
            started_at: row.created_at,
            prompts: u64::try_from(row.prompts).unwrap_or(0),
            answers: u64::try_from(row.answers).unwrap_or(0),
        }
    }
}

/// Delete what a project tracked
///
/// Its prompts, its answers and every figure made from them. The engines are turned off and the imports stop at once;
/// the rows are removed within minutes, and the status of the project says so until they are gone. What the deleted
/// samples cost this month still counts towards the monthly ceiling. It cannot be undone, so only an owner of the
/// workspace deletes, and no key does.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/visibility",
    operation_id = "deleteVisibility",
    params(("id" = Uuid, Path, description = "The project."), DeletionQuery),
    responses(
        (status = 202, description = "The deletion runs.", body = DeletionView),
        (status = 422, description = "The confirmation is not the domain of the project.")
    )
)]
pub(crate) async fn delete_visibility(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<DeletionQuery>,
) -> ApiResult<(StatusCode, Json<DeletionView>)> {
    let Opened { txn, project, site } = open(&cx, &caller, id).await?;
    if !same_domain(&query.confirm, &site.domain) {
        return Err(Problem::new(422, "not_confirmed", NOT_CONFIRMED).into());
    }
    let row = deleting::start(&cx, &txn, project, &caller).await?;
    txn.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(DeletionView::from(row))))
}
