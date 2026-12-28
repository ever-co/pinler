// SPDX-License-Identifier: Apache-2.0
//! The plan of the destination a person picked for an entry. Pinler keeps the choice and pays for none.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use sea_orm::ActiveValue::Set;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use utoipa::ToSchema;
use uuid::Uuid;

use super::entries::{Shown, changed_meanwhile, conflict, not_found};
use super::{Opened, open};
use crate::catalogue::{destinations, playbook};
use crate::entries::{Happened, find, moved};
use crate::entry_views::SubmissionView;
use crate::summary::CLOSED;
use crate::tables::entry;
use crate::terms::plan_named;

/// The sentence of an entry that ended.
pub(crate) const ENDED: &str = "This submission is closed. A plan is picked while it is open.";

pub(crate) fn plan_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("choose_submission_plan"))
        .changes(
            super::shown::entry("Keeps this plan of the destination for this entry. Nothing is bought.")
                .shows("Plan until now", "plan"),
        )
        .description("Keep which plan of the destination the person picked for a submission, such as its free listing or a paid one. get_destination gives the plans with their prices in terms.plans. Show the person the price and let them choose: Pinler pays for no plan, and a paid one is bought by a person on the destination's own site. Null takes the choice back.")
        .hints(ToolHints::writes().destructive(false).idempotent(true))
        .rename(Member::path("id"), "projectId")
}

/// The plan to keep.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SubmissionPlanInput)]
pub(crate) struct PlanInput {
    /// The name of one of the destination's plans, as terms.plans gives it. Null for none.
    #[schema(required = true, min_length = 1, max_length = 160)]
    plan: Option<String>,
}

/// Keep which plan of the destination the person picked
///
/// The destination's own plans with their prices are in its terms. Pinler keeps the choice with the entry and its
/// history, and pays for none: a person buys a paid plan on the destination's own site. The text of the entry and its
/// approval stay as they are. A badge or link back that is asked only on the free route is not looked for on a paid
/// plan.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/submissions/{submissionId}/plan",
    operation_id = "chooseSubmissionPlan",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    request_body = PlanInput,
    responses((status = 200, description = "Successful response.", body = SubmissionView))
)]
pub(crate) async fn choose_submission_plan(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
    Body(input): Body<PlanInput>,
) -> ApiResult<Json<SubmissionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    let shown = Shown::new(&cx);
    if input.plan == row.plan {
        return Ok(Json(shown.view(row)));
    }
    if CLOSED.contains(&row.state) {
        return Err(conflict(ENDED).into());
    }
    let detail = match &input.plan {
        None => Map::from_iter([("plan".to_owned(), Value::Null)]),
        Some(name) => {
            let catalogue = destinations(&cx)?;
            let destination = playbook(&catalogue, &row.destination_id)?;
            let picked = plan_named(&destination, name).ok_or_else(|| {
                let sentence = format!("{} has no plan of this name.", destination.name);
                conflict(sentence)
            })?;
            // The price of the day it was picked: the catalog may give another one later.
            Map::from_iter([
                ("plan".to_owned(), json!(picked.name)),
                ("price".to_owned(), json!(picked.price)),
                ("currency".to_owned(), json!(picked.currency)),
                ("period".to_owned(), json!(picked.period)),
            ])
        }
    };
    let choice = entry::ActiveModel {
        plan: Set(input.plan),
        ..Default::default()
    };
    let happened = Happened {
        detail,
        ..Happened::new("plan")
    };
    let saved = moved(&txn, &row, choice, happened, cx.ids().next(), cx.now()).await?;
    let saved = saved.ok_or_else(changed_meanwhile)?;
    txn.commit().await?;
    Ok(Json(shown.view(saved)))
}
