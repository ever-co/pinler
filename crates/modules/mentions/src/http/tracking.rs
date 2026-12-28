// SPDX-License-Identifier: Apache-2.0
//! Every saved question asked on one answer route at a fixed interval. A first call says what that makes and costs; a
//! second one, with the revision of the first, schedules it.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_research_api::{
    Estimate, Research, TrackAction, TrackAsked, TrackOutcome, TrackStep,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa::openapi::schema::AdditionalProperties;
use utoipa::openapi::{Object, ObjectBuilder, Type};
use uuid::Uuid;

use super::questions::{WIDER, conflict};
use super::views::{CostView, EstimateView, TrackedView, TrackingView};
use super::{Opened, open};
use crate::domain::product::Product;
use crate::domain::questions::question_input;
use crate::neighbours::profile;
use crate::questions::{find, hold};
use crate::tables::question_set;

const MINUTES_IN_30_DAYS: f64 = 43_200.0;
/// The fields of an answer route that Pinler fills.
const FILLED: [&str; 3] = ["prompt", "brand", "comparisonDomains"];

const WHICH_REVISION: &str = "Give the revision from the preview to confirm.";
const NONE_SAVED: &str = "Save buyer questions first, then track them.";
const CHANGED_SINCE_PREVIEW: &str =
    "The buyer questions changed since the preview. Preview again, then schedule.";

const PREVIEW: &str =
    "The default stands in the schema now; without it an agent gets the preview as before.";

pub(crate) fn track_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("track_buyer_questions"))
        .changes(super::shown::questions("Asks these questions on a schedule."))
        .description("Ask every saved buyer question on one answer route every intervalMinutes. Without confirm it schedules nothing and returns the number of new schedules, the runs they make every 30 days and the estimate for one run, which joins the project's estimates: show that to the person before confirming, since every scheduled run can cost money. To confirm, pass the revision from the preview; if the questions were saved again since, the confirm is refused and you preview again. Options carry the route's other fields, such as engine or model, never prompt, brand or comparisonDomains.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("revision", WIDER)
        .differs("confirm", PREVIEW)
}

/// The fields of an answer route, which its plugin decides.
fn route_fields() -> Object {
    let object = ObjectBuilder::new().schema_type(Type::Object);
    let any = AdditionalProperties::FreeForm(true);
    let fields = object.additional_properties(Some(any));
    let what =
        "The answer route's fields apart from the question, the product name and the competitors.";
    fields.description(Some(what)).build()
}

/// On which route the questions are asked, and how often.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = TrackBuyerQuestionsInput)]
pub(crate) struct TrackInput {
    #[schema(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    provider_id: String,
    #[schema(schema_with = route_fields, required = false)]
    options: Option<Map<String, Value>>,
    #[schema(minimum = 15, maximum = 525_600)]
    interval_minutes: u32,
    /// Without it, nothing is scheduled and the answer says what scheduling would do.
    #[schema(nullable = false, default = false)]
    confirm: Option<bool>,
    /// The revision the preview returned. A confirm schedules only the questions of that revision.
    #[schema(nullable = false, minimum = 0)]
    revision: Option<i32>,
}

/// Runs in 30 days, to one decimal.
fn runs_per_30_days(schedules: usize, interval_minutes: u32) -> f64 {
    let schedules = u32::try_from(schedules).unwrap_or(u32::MAX);
    let runs = f64::from(schedules) * MINUTES_IN_30_DAYS / f64::from(interval_minutes);
    (runs * 10.0).round() / 10.0
}

fn estimate_view(estimate: Estimate) -> EstimateView {
    EstimateView {
        metered_runs: estimate.metered_runs,
        planned_calls: estimate.planned_calls,
        cost: estimate.cost.map(CostView::from),
    }
}

/// How many questions a call starts to track and updates, planned or done.
struct Changes {
    to_track: usize,
    to_update: usize,
}

impl Changes {
    fn planned(steps: &[TrackStep]) -> Self {
        let count = |wanted: &[TrackAction]| {
            let steps = steps.iter();
            steps.filter(|step| wanted.contains(&step.action)).count()
        };
        Self {
            to_track: count(&[TrackAction::Schedule, TrackAction::Create]),
            to_update: count(&[TrackAction::Update]),
        }
    }

    /// Of a confirm. Another one may have come first, so only what this one did counts.
    const fn done(outcome: &TrackOutcome) -> Self {
        Self {
            to_track: outcome.tracked.len(),
            to_update: outcome.updated.len(),
        }
    }
}

fn view(
    asked: &TrackAsked,
    revision: i32,
    estimate: Estimate,
    changes: &Changes,
    done: TrackOutcome,
) -> TrackingView {
    let questions = asked.requests.len();
    TrackingView {
        provider_id: asked.provider.clone(),
        revision,
        questions,
        to_track: changes.to_track,
        to_update: changes.to_update,
        already_tracked: questions - changes.to_track,
        interval_minutes: asked.interval_minutes,
        runs_per30_days: runs_per_30_days(changes.to_track, asked.interval_minutes),
        estimate: estimate_view(estimate),
        tracked: done.tracked.into_iter().map(TrackedView::from).collect(),
        updated: done.updated.into_iter().map(TrackedView::from).collect(),
    }
}

/// The question, the product's name and the competitors come from what is saved, never from the caller.
fn leaves_them_out(options: &Map<String, Value>) -> Result<(), Problem> {
    let filled = FILLED.iter().filter(|field| options.contains_key(**field));
    let filled: Vec<&str> = filled.copied().collect();
    if filled.is_empty() {
        return Ok(());
    }
    let fields = filled.join(", ");
    let sentence = format!("Leave out {fields}: Pinler fills them from the saved questions.");
    Err(Problem::bad_request(sentence))
}

/// Track the buyer questions
///
/// Asks every saved question on one answer route every so many minutes. Without `confirm` nothing is scheduled: the answer
/// says how many new schedules that would make, how many runs they add in 30 days and what one run is estimated to
/// use. That estimate joins the project's estimates. To confirm, send the revision the preview returned; it is refused
/// when the questions changed since. A question already asked on the route with the same options is left alone; one asked
/// with an older product name or competitors takes the current ones on its present schedule.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/buyer-questions/track",
    operation_id = "trackBuyerQuestions",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = TrackInput,
    responses((status = 200, description = "Successful response.", body = TrackingView))
)]
pub(crate) async fn track_buyer_questions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<TrackInput>,
) -> ApiResult<Json<TrackingView>> {
    let confirmed = input.confirm == Some(true);
    if confirmed && input.revision.is_none() {
        return Err(Problem::bad_request(WHICH_REVISION).into());
    }
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = find(&txn, opened.id).await?;
    txn.rollback().await?;
    let Some(row) = row.filter(|row| !row.questions.is_empty()) else {
        return Err(conflict(NONE_SAVED).into());
    };
    if confirmed && input.revision != Some(row.revision) {
        return Err(conflict(CHANGED_SINCE_PREVIEW).into());
    }
    let asked = asked(&cx, &opened, &input, &row).await?;
    let research = cx.service::<dyn Research>(&opened.scope).await?;
    let plan = research.plan(&opened.call, asked.clone()).await??;
    let estimate = plan.estimate;
    if !confirmed {
        let changes = Changes::planned(&plan.steps);
        let nothing = TrackOutcome::default();
        return Ok(Json(view(
            &asked,
            row.revision,
            estimate,
            &changes,
            nothing,
        )));
    }
    let txn = cx.txn(&opened.scope).await?;
    // Confirms of one project take turns on its list, so two at once never schedule a question twice.
    if !hold(&txn, opened.id, row.revision).await? {
        return Err(conflict(CHANGED_SINCE_PREVIEW).into());
    }
    let done = research.track(&opened.call, &txn, asked.clone()).await??;
    txn.commit().await?;
    let changes = Changes::done(&done);
    Ok(Json(view(&asked, row.revision, estimate, &changes, done)))
}

/// Each saved question with the values its route takes.
async fn asked(
    cx: &ModuleContext,
    opened: &Opened,
    input: &TrackInput,
    row: &question_set::Model,
) -> ApiResult<TrackAsked> {
    let options = input.options.clone().unwrap_or_default();
    leaves_them_out(&options)?;
    let profile = profile(cx, &opened.scope, &opened.call, opened.id).await?;
    let brand = Product::of(&opened.project, profile.as_ref()).called();
    let requests = row
        .questions
        .iter()
        .map(|question| question_input(&options, question, brand, &row.competitors));
    Ok(TrackAsked {
        project: opened.id,
        provider: input.provider_id.clone(),
        requests: requests.collect(),
        interval_minutes: input.interval_minutes,
    })
}
