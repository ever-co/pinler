// SPDX-License-Identifier: Apache-2.0
//! The action plan of a project: what its research advised to do, the most urgent first, and what a person decided
//! about each. An action is verified only with a later run of the same measurement, so nobody marks work as done by
//! its own word.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use uuid::Uuid;

use super::{Opened, open};
use crate::actions::{self, Change};
use crate::runs;
use crate::supplier::Supplier;
use crate::tables::run;
use crate::views::{ActionPatch, ActionView};

const EMPTY: &str = "Provide at least one action update.";
const NOT_FOUND: &str = "Action was not found.";
const RUN_NOT_FOUND: &str = "Verification run was not found.";
const NEEDS_RUN: &str = "A later completed measurement is required to verify an action.";
const NOT_LATER: &str =
    "Verification requires a later completed run with the same measurement settings.";
const NOT_FRESH: &str = "Verification needs a fresh capture. Reprocessing the same saved evidence cannot verify a change.";
const CHANGED: &str = "The action changed meanwhile. Read it again.";

fn unverified(sentence: &str) -> Problem {
    Problem::conflict("action_not_verified", sentence)
}

/// List prioritized project recommendations
///
/// What the completed runs of the project advised, high priority first, then the newest.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/actions",
    operation_id = "listActions",
    tag = "Plans",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "The actions of the project.", body = Vec<ActionView>))
)]
pub(crate) async fn list_actions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(paging): Query<Paging>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<ActionView>>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    let page = (paging.limit(), paging.offset());
    let rows = actions::page(&txn, id, page).await?;
    txn.rollback().await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// Record a decision or attach a verification run
///
/// Changes the status, priority, owner or work reference of an action. Verified needs a later completed run with the
/// same measurement settings.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/actions/{actionId}",
    operation_id = "updateAction",
    tag = "Plans",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("actionId" = Uuid, Path, description = "The action.")
    ),
    request_body = ActionPatch,
    responses((status = 200, description = "The action as saved.", body = ActionView))
)]
pub(crate) async fn update_action(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, action_id)): Path<(Uuid, Uuid)>,
    Body(patch): Body<ActionPatch>,
) -> ApiResult<Json<ActionView>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    let change = Change::from(patch);
    if change.is_empty() {
        txn.rollback().await?;
        return Err(Problem::bad_request(EMPTY).into());
    }
    let found = actions::find(&txn, id, action_id).await?;
    let row = found.ok_or_else(|| Problem::not_found(NOT_FOUND))?;
    if change.lacks_proof(&row) {
        return Err(unverified(NEEDS_RUN).into());
    }
    let proof = change.verification_of(&row);
    let proof = proof.filter(|proof| Some(*proof) != row.verification_run_id);
    if let Some(proof) = proof {
        let later = runs::find(&txn, id, proof).await?;
        let later = later.ok_or_else(|| Problem::not_found(RUN_NOT_FOUND))?;
        let advised = runs::find(&txn, id, row.run_id).await?;
        let advised = advised.ok_or_else(|| Problem::not_found(NOT_FOUND))?;
        txn.rollback().await?;
        verify(&cx, &TenantScope::of(&caller), &advised, &later).await?;
    } else {
        txn.rollback().await?;
    }
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let saved = actions::change(&txn, &row, change, cx.now()).await?;
    txn.commit().await?;
    let saved = saved.ok_or_else(|| Problem::conflict("action_changed", CHANGED))?;
    Ok(Json(saved.into()))
}

/// Refuses a run that does not show the work.
async fn verify(
    cx: &ModuleContext,
    scope: &TenantScope,
    advised: &run::Model,
    later: &run::Model,
) -> ApiResult<()> {
    if !actions::measures_again(advised, later) {
        return Err(unverified(NOT_LATER).into());
    }
    let supplier = Supplier::named(cx, scope, &advised.provider_id).await?;
    let samples = supplier.map_or_default(|supplier| supplier.sample_fields(&advised.capability));
    if !actions::is_fresh(advised, later, &samples) {
        return Err(unverified(NOT_FRESH).into());
    }
    Ok(())
}
