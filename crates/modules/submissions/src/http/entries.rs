// SPDX-License-Identifier: Apache-2.0
//! The entries of a project: listed, read, approved, handed over, recorded where they went, withdrawn and skipped.
//!
//! Pinler never sends a web form and never signs in anywhere: a person, or their own agent with their own login or key,
//! sends the approved entry, and brings back the address it got.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destination_api::{
    Automation, Handoff, Method, Playbook, PreparedChange, ReceiptAsked,
};
use ever_pinler_destinations::Catalogue;
use ever_pinler_destinations::handoff::{NO_ROUTE, same_receipt};
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use sea_orm::ActiveValue::Set;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Opened, open};
use crate::build::host_failed;
use crate::catalogue::destinations;
use crate::entries::{Happened, change_of, events, find, moved, page, receipt_of, write_receipt};
use crate::entry_views::{
    ApproveInput, EntryFilter, EventView, HandoffView, ReceiptView, ResultInput,
    SubmissionDetailView, SubmissionView, UNKNOWN_STATE,
};
use crate::schedule::follow_later;
use crate::tables::entry;
use crate::tables::kinds::{Route, State as EntryState};
use crate::terms::{PlanView, plan_named};
use crate::views::DestinationSummaryView;
use crate::ways::way_in;

/// The sentence for an entry approved for content it no longer has.
const REAPPROVE: &str = "The entry changed since it was approved. Review it again.";

/// The states an entry can be withdrawn from.
const WITHDRAWABLE: [EntryState; 4] = [
    EntryState::Draft,
    EntryState::Approved,
    EntryState::NeedsYou,
    EntryState::Uncertain,
];

pub(crate) fn not_found() -> Problem {
    Problem::not_found("Submission was not found.")
}

pub(crate) fn conflict(sentence: impl Into<String>) -> Problem {
    Problem::conflict("submission_conflict", sentence)
}

pub(crate) fn changed_meanwhile() -> Problem {
    conflict("The submission changed meanwhile. Read it again.")
}

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_submissions"))
        .description("List submissions, most recently changed first, optionally in one state.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .differs("limit", super::destinations::PAGES)
        .differs("offset", super::destinations::PAGES)
}

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_submission"))
        .description("Read a submission with the prepared change and its history.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// A change of one entry that a second call repeats without more effect.
fn closes() -> ToolHints {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    hints.open_world(false)
}

fn keeps() -> ToolHints {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    hints.open_world(false)
}

pub(crate) fn approve_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("approve_submission"))
        .description("Approve a prepared entry after the person has read it. Pass the contentHash of the version they saw: a changed entry is refused and needs a new review. A program with a key is always refused: the person then approves the entry in Pinler.")
        .hints(keeps())
        .rename(Member::path("id"), "projectId")
        .a_person_decides(
            of_entry("Approves this entry exactly as it stands here. It can be sent from then on.")
                .version("contentHash"),
        )
}

/// A decision on one entry, which the person sees with its destination.
fn of_entry(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_submission"))
        .shows("Destination", "destination.name")
        .shows("Page of the destination", "destination.url")
        .shows("Entry", "change.entry")
        .shows("Pull request", "change.pullRequest.title")
        .shows("Text of the pull request", "change.pullRequest.body")
        .shows("Issue", "change.issue.title")
        .shows("Text of the issue", "change.issue.body")
        .shows("Name in the registry", "change.registry.name")
        .shows("Texts of the form", "change.form.fields[].text")
        .shows("Summary", "change.summary")
        .shows("Description", "change.description")
        .shows("Form", "change.form.url")
}

pub(crate) fn handoff_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_submission_handoff"))
        .description("Read an approved entry with the steps to send it from the GitHub login on this machine, and the prefilled link for sending it by hand. Pinler never receives that login.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn result_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("record_submission_result"))
        .description("Record the pull request, issue, registry or listing address after sending an approved entry. Repeating the same address changes nothing. For a form, a page on the destination's own site is its listing page, which Pinler follows; the form's own page and any page elsewhere are a confirmation. After a confirmation, record the listing page once the destination shows the product. Until that page shows the product, recording another page on the site replaces it. A program with a key is always refused: the person then records the address you give them in Pinler.")
        .hints(keeps())
        .rename(Member::path("id"), "projectId")
        .constant(Member::body("route"), "agent")
        .differs("url", "The tool takes what the API takes: from 8 to 500 characters, read as an address by the operation itself.")
        .a_person_decides(
            of_entry("Records that this entry was sent, with this address as its proof. Pinler follows it from then on.")
                .shows("State until now", "state")
                .shows("Recorded address until now", "receipt.url")
                .shows("New address", "input.url"),
        )
}

pub(crate) fn withdraw_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("withdraw_submission"))
        .changes(super::shown::entry("Takes this entry back."))
        .description("Withdraw a submission that has not been sent. The destination can be prepared again later.")
        .hints(closes())
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

pub(crate) fn skip_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("skip_submission"))
        .changes(super::shown::entry("Leaves this entry out."))
        .description("Record that the person decided not to submit a prepared draft.")
        .hints(closes())
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

/// The entries of the project, with the destinations the catalog has now.
pub(crate) struct Shown {
    catalogue: Option<std::sync::Arc<Catalogue>>,
    now: time::OffsetDateTime,
}

impl Shown {
    /// A catalog that cannot be read shows the entries without their destinations, as the old view did.
    pub(crate) fn new(cx: &ModuleContext) -> Self {
        Self {
            catalogue: destinations(cx).ok(),
            now: cx.now(),
        }
    }

    pub(crate) fn playbook(&self, id: &str) -> Option<&Playbook> {
        self.catalogue.as_ref()?.get(id)
    }

    pub(crate) fn view(&self, row: entry::Model) -> SubmissionView {
        let playbook = self.playbook(&row.destination_id).cloned();
        SubmissionView::of(row, playbook.as_ref(), self.now)
    }

    fn summary(&self, id: &str) -> Option<DestinationSummaryView> {
        let playbook = self.playbook(id)?;
        Some(DestinationSummaryView::of(playbook, self.now))
    }
}

/// List prepared and sent submissions
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions",
    operation_id = "listSubmissions",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project."), EntryFilter, Paging),
    responses((status = 200, description = "Successful response.", body = Vec<SubmissionView>))
)]
pub(crate) async fn list_submissions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<EntryFilter>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<SubmissionView>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let state = match filter.state.as_deref() {
        None => None,
        Some(word) => {
            Some(EntryState::parse(word).ok_or_else(|| Problem::bad_request(UNKNOWN_STATE))?)
        }
    };
    let rows = page(&txn, project, state, paging).await?;
    txn.rollback().await?;
    let shown = Shown::new(&cx);
    Ok(Json(rows.into_iter().map(|row| shown.view(row)).collect()))
}

/// Read one submission with its latest events
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/{submissionId}",
    operation_id = "getSubmission",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    responses((status = 200, description = "Successful response.", body = SubmissionDetailView))
)]
pub(crate) async fn get_submission(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SubmissionDetailView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    let happened = events(&txn, row.id).await?;
    txn.rollback().await?;
    let submission = Shown::new(&cx).view(row);
    let events = happened.into_iter().map(EventView::from).collect();
    Ok(Json(SubmissionDetailView { submission, events }))
}

/// Approve the exact version a person reviewed
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/approve",
    operation_id = "approveSubmission",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    request_body = ApproveInput,
    responses((status = 200, description = "Successful response.", body = SubmissionView))
)]
pub(crate) async fn approve_submission(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
    Body(input): Body<ApproveInput>,
) -> ApiResult<Json<SubmissionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    let shown = Shown::new(&cx);
    let approved_already = row.state == EntryState::Approved
        && row.approved_hash.as_deref() == Some(input.content_hash.as_str());
    if approved_already {
        txn.rollback().await?;
        return Ok(Json(shown.view(row)));
    }
    if row.state != EntryState::Draft {
        return Err(conflict("Only a draft can be approved.").into());
    }
    if input.content_hash != row.content_hash {
        return Err(conflict(
            "The entry changed since it was shown. Review it again before approving it.",
        )
        .into());
    }
    let has_problems = row
        .problems
        .as_array()
        .is_some_and(|problems| !problems.is_empty());
    if has_problems {
        return Err(conflict("Solve the problems listed on the entry before approving it.").into());
    }
    let catalogue = destinations(&cx)?;
    let playbook = crate::catalogue::playbook(&catalogue, &row.destination_id)?;
    let closed = playbook.automation == Automation::Closed;
    let takes_nothing = closed || playbook.method == Method::None;
    if takes_nothing {
        return Err(conflict(format!("{} does not take submissions.", playbook.name)).into());
    }
    let by_hand = handoff(&cx, &caller, change_of(&row).as_ref()).await?;
    if by_hand.steps.is_empty() {
        let sentence = format!(
            "Pinler has no way to send an entry to {} yet.",
            playbook.name
        );
        return Err(conflict(sentence).into());
    }
    let now = cx.now();
    let approval = entry::ActiveModel {
        state: Set(EntryState::Approved),
        approved_hash: Set(Some(row.content_hash.clone())),
        approved_at: Set(Some(now)),
        error: Set(None),
        ..Default::default()
    };
    let happened = Happened::new("approved").with("contentHash", json!(row.content_hash));
    let saved = moved(&txn, &row, approval, happened, cx.ids().next(), now).await?;
    let saved = saved.ok_or_else(changed_meanwhile)?;
    txn.commit().await?;
    Ok(Json(shown.view(saved)))
}

/// Read what an agent needs to send an approved entry
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/{submissionId}/handoff",
    operation_id = "getSubmissionHandoff",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    responses((status = 200, description = "Successful response.", body = HandoffView))
)]
pub(crate) async fn get_submission_handoff(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<HandoffView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    txn.rollback().await?;
    let shown = Shown::new(&cx);
    if row.state == EntryState::Sent {
        return Ok(Json(handed_over(&shown, &row, Handoff::default())));
    }
    if row.state != EntryState::Approved {
        return Err(conflict("Approve the entry before sending it.").into());
    }
    if row.approved_hash.as_deref() != Some(row.content_hash.as_str()) {
        return Err(conflict(REAPPROVE).into());
    }
    let by_hand = handoff(&cx, &caller, change_of(&row).as_ref()).await?;
    if by_hand.steps.is_empty() {
        return Err(conflict(NO_ROUTE).into());
    }
    Ok(Json(handed_over(&shown, &row, by_hand)))
}

/// How the entry goes out by hand, as its way in says it. Nothing for an entry without one.
async fn handoff(
    cx: &ModuleContext,
    caller: &Principal,
    change: Option<&PreparedChange>,
) -> Result<Handoff, ApiError> {
    let Some(change) = change else {
        return Ok(Handoff::default());
    };
    let Some(way) = way_in(cx, &TenantScope::of(caller), change.method).await else {
        return Ok(Handoff::default());
    };
    let call = cx.call(&caller.workspace);
    way.handoff(&call, change).await.map_err(host_failed)
}

/// A sent entry tells where it went and gives nothing to send it a second time.
fn handed_over(shown: &Shown, row: &entry::Model, by_hand: Handoff) -> HandoffView {
    let mut change = row.change.clone();
    let checklist = take_checklist(&mut change);
    HandoffView {
        submission_id: row.id,
        state: row.state.word(),
        content_hash: row.content_hash.clone(),
        destination: shown.summary(&row.destination_id),
        change,
        checklist,
        plan: picked_plan(shown, row),
        steps: by_hand.steps,
        manual_link: by_hand.link,
        receipt: receipt_of(row).map(ReceiptView::from),
    }
}

/// The plan of an entry as the catalog describes it now, or none when nobody picked one or the catalog lost it.
fn picked_plan(shown: &Shown, row: &entry::Model) -> Option<PlanView> {
    let playbook = shown.playbook(&row.destination_id)?;
    let plan = plan_named(playbook, row.plan.as_deref()?)?;
    Some(PlanView::from(plan))
}

fn take_checklist(change: &mut Value) -> Vec<String> {
    let taken = change
        .as_object_mut()
        .and_then(|members| members.remove("checklist"));
    let items = taken.and_then(|value| serde_json::from_value(value).ok());
    items.unwrap_or_default()
}

/// Record where an approved submission was sent
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/result",
    operation_id = "recordSubmissionResult",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    request_body = ResultInput,
    responses((status = 200, description = "Successful response.", body = SubmissionView))
)]
pub(crate) async fn record_submission_result(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
    Body(input): Body<ResultInput>,
) -> ApiResult<Json<SubmissionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    let shown = Shown::new(&cx);
    let site = shown
        .playbook(&row.destination_id)
        .map(|playbook| playbook.url.clone());
    let change = change_of(&row).ok_or_else(|| Problem::bad_request(NO_ROUTE))?;
    let way = way_in(&cx, &TenantScope::of(&caller), change.method).await;
    let way = way.ok_or_else(|| Problem::bad_request(NO_ROUTE))?;
    let asked = ReceiptAsked {
        change,
        url: input.url,
        site,
    };
    let receipt = way.receipt(&cx.call(&caller.workspace), asked).await;
    let receipt = receipt
        .map_err(host_failed)?
        .map_err(|refused| Problem::bad_request(refused.sentence))?;
    let now = cx.now();
    if row.state == EntryState::Sent {
        let recorded = receipt_of(&row);
        if recorded
            .as_ref()
            .is_some_and(|recorded| same_receipt(recorded, &receipt))
        {
            txn.rollback().await?;
            return Ok(Json(shown.view(row)));
        }
        // A form often answers with a confirmation first. The listing page it leads to can be recorded once it exists,
        // and a listing page recorded by mistake can be replaced until the destination shows the product.
        let recorded_kind = recorded.as_ref().map(|recorded| recorded.kind.as_str());
        let listing_found = recorded_kind == Some("form") && receipt.kind == "listing";
        let listing_moved = recorded_kind == Some("listing") && receipt.kind == "listing";
        if !listing_found && !listing_moved {
            let at = recorded.map_or_default(|recorded| recorded.url);
            return Err(conflict(format!("This submission was already recorded at {at}.")).into());
        }
        let mut values = entry::ActiveModel::default();
        write_receipt(&mut values, &receipt);
        let happened = Happened::new("recorded").with("receipt", json!(receipt));
        let saved = moved(&txn, &row, values, happened, cx.ids().next(), now).await?;
        let saved = saved.ok_or_else(changed_meanwhile)?;
        follow_later(&cx, &txn, &saved).await?;
        txn.commit().await?;
        return Ok(Json(shown.view(saved)));
    }
    // After an interrupted send, the person can record the pull request they found on GitHub.
    let recordable = matches!(row.state, EntryState::Approved | EntryState::Uncertain);
    if !recordable {
        return Err(conflict("Approve the entry before recording where it was sent.").into());
    }
    if row.approved_hash.as_deref() != Some(row.content_hash.as_str()) {
        return Err(conflict(REAPPROVE).into());
    }
    let route = if input.route.as_deref() == Some("agent") {
        Route::Agent
    } else {
        Route::Manual
    };
    let mut values = entry::ActiveModel {
        state: Set(EntryState::Sent),
        route: Set(Some(route)),
        ..Default::default()
    };
    write_receipt(&mut values, &receipt);
    let route_word = if route == Route::Agent {
        "agent"
    } else {
        "manual"
    };
    let happened = Happened::new("sent")
        .with("route", json!(route_word))
        .with("receipt", json!(receipt));
    let saved = moved(&txn, &row, values, happened, cx.ids().next(), now).await?;
    let saved = saved.ok_or_else(changed_meanwhile)?;
    follow_later(&cx, &txn, &saved).await?;
    txn.commit().await?;
    Ok(Json(shown.view(saved)))
}

/// Withdraw a submission that was not sent
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/withdraw",
    operation_id = "withdrawSubmission",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    responses((status = 200, description = "Successful response.", body = SubmissionView))
)]
pub(crate) async fn withdraw_submission(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SubmissionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    // A sent entry stays open on the destination, so withdrawing it here would free the list for a second entry.
    if row.receipt_kind.is_some() {
        let sentence = "This entry was already sent. Close it on the destination, and Pinler records it as closed at its next check.";
        return Err(conflict(sentence).into());
    }
    close(&cx, txn, row, &WITHDRAWABLE, EntryState::Withdrawn).await
}

/// Skip a draft submission
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/skip",
    operation_id = "skipSubmission",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    responses((status = 200, description = "Successful response.", body = SubmissionView))
)]
pub(crate) async fn skip_submission(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SubmissionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    close(&cx, txn, row, &[EntryState::Draft], EntryState::Skipped).await
}

/// Closes an entry from one of the states it may be closed from. An entry closed already stays as it is.
async fn close(
    cx: &ModuleContext,
    txn: ever_pinler_db::TenantTxn,
    row: entry::Model,
    allowed: &[EntryState],
    state: EntryState,
) -> ApiResult<Json<SubmissionView>> {
    let shown = Shown::new(cx);
    if row.state == state {
        txn.rollback().await?;
        return Ok(Json(shown.view(row)));
    }
    if !allowed.contains(&row.state) {
        let from = row.state.word().replace('_', " ");
        let to = state.word();
        return Err(conflict(format!("A {from} submission cannot be {to}.")).into());
    }
    let values = entry::ActiveModel {
        state: Set(state),
        ..Default::default()
    };
    let kind = if state == EntryState::Skipped {
        "skipped"
    } else {
        "withdrawn"
    };
    let happened = Happened::new(kind).from(row.state);
    let saved = moved(&txn, &row, values, happened, cx.ids().next(), cx.now()).await?;
    let saved = saved.ok_or_else(changed_meanwhile)?;
    txn.commit().await?;
    Ok(Json(shown.view(saved)))
}
