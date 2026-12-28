// SPDX-License-Identifier: Apache-2.0
//! The headlines of the plan: added, listed, changed, scheduled and declined.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_text_rules::words::text_key;
use sea_orm::ActiveValue::Set;
use uuid::Uuid;

use super::{Opened, PAGES, open};
use crate::adding::add;
use crate::headlines::{NotKept, Page, change, find, gate, list};
use crate::planned::{filled, single_spaced};
use crate::tables::headline;
use crate::tables::kinds::HeadlineState;
use crate::views::{
    AddedInput, AddedSummary, AddedView, HeadlineFilter, HeadlineUpdate, HeadlineView, SkippedView,
};

/// The headline a change is about, as a person sees it when the call has to wait.
pub(super) fn change_of_headline(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_content_headline"))
        .shows("Headline until now", "headline")
}

fn tool(name: &'static str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name)).rename(Member::path("id"), "projectId")
}

/// A change inside Pinler that can be brought back.
fn changes() -> ToolHints {
    ToolHints::writes().destructive(false).open_world(false)
}

pub(super) fn add_tool() -> ToolNote {
    tool("add_content_headlines")
        .description("Add up to 100 headlines to the writing queue. Each one is checked alone: duplicates, year variants of a queued headline, avoided topics and excluded competitors come back skipped with a reason.")
        .hints(changes().idempotent(false))
        .trim(&["headlines[].headline"])
}

pub(super) fn list_tool() -> ToolNote {
    tool("list_content_headlines")
        .description("List headlines, most recently changed first, optionally in one state.")
        .hints(ToolHints::reads())
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(super) fn get_tool() -> ToolNote {
    tool("get_content_headline")
        .description("Read one headline with its brief and the research it was suggested from.")
        .hints(ToolHints::reads())
}

pub(super) fn update_tool() -> ToolNote {
    tool("update_content_headline")
        .changes(change_of_headline("Changes this headline."))
        .description("Reword, change the slug, write the brief or prioritize a suggested or scheduled headline. A prioritized headline is written before the others. A null brief clears it.")
        .hints(changes().idempotent(true))
        .trim(&["headline"])
}

pub(super) fn schedule_tool() -> ToolNote {
    tool("schedule_content_headline")
        .undone_by(
            Undo::by(ToolName::from_static("decline_content_headline")).answer("headlineId", "id"),
        )
        .changes(change_of_headline("Puts this headline into the queue."))
        .description("Put a suggested or declined headline in the writing queue.")
        .hints(changes().idempotent(true))
        .body(ToolBody::EmptyObject)
}

pub(super) fn decline_tool() -> ToolNote {
    tool("decline_content_headline")
        .changes(change_of_headline("Declines this headline."))
        .description("Take a suggested or scheduled headline out of the plan. It can be scheduled again later.")
        .hints(changes().destructive(true).idempotent(true))
        .body(ToolBody::EmptyObject)
}

/// Add headlines to the writing queue
///
/// Each headline is checked on its own. Those that pass go straight to the queue; the others come back with a reason and
/// nothing is stored for them.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/headlines",
    operation_id = "addContentHeadlines",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = AddedInput,
    responses((status = 200, description = "Successful response.", body = AddedView))
)]
pub(super) async fn add_content_headlines(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<AddedInput>,
) -> ApiResult<Json<AddedView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let outcomes = add(&txn, project.id, &input.headlines, cx.ids(), cx.now()).await?;
    txn.commit().await?;
    let mut inserted = Vec::new();
    let mut skipped = Vec::new();
    for (index, outcome) in outcomes.into_iter().enumerate() {
        match outcome {
            Ok(row) => inserted.push(HeadlineView::from(row)),
            Err(why) => skipped.push(SkippedView::of(index, why)),
        }
    }
    let summary = AddedSummary {
        inserted: inserted.len(),
        skipped: skipped.len(),
    };
    Ok(Json(AddedView {
        inserted,
        skipped,
        summary,
    }))
}

/// List headlines
///
/// Suggested headlines come best opportunity first, by their evidence score. Every other list comes most recently changed
/// first.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/headlines",
    operation_id = "listContentHeadlines",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project."), HeadlineFilter, Paging),
    responses((status = 200, description = "Successful response.", body = Vec<HeadlineView>))
)]
pub(super) async fn list_content_headlines(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<HeadlineFilter>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<HeadlineView>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let page = Page {
        limit: paging.limit(),
        offset: paging.offset(),
    };
    let rows = list(&txn, project.id, filter.state, page).await?;
    txn.rollback().await?;
    Ok(Json(rows.into_iter().map(HeadlineView::from).collect()))
}

/// Read one headline
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/headlines/{headlineId}",
    operation_id = "getContentHeadline",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
    ),
    responses((status = 200, description = "Successful response.", body = HeadlineView))
)]
pub(super) async fn get_content_headline(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, headline)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<HeadlineView>> {
    let Found { txn, row, .. } = found(&cx, &caller, id, headline).await?;
    txn.rollback().await?;
    Ok(Json(row.into()))
}

/// Reword, brief or prioritize a suggested or scheduled headline
///
/// A new wording or slug meets the same checks as a new headline. Clearing the brief takes null.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/content/headlines/{headlineId}",
    operation_id = "updateContentHeadline",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
    ),
    request_body = HeadlineUpdate,
    responses((status = 200, description = "Successful response.", body = HeadlineView))
)]
pub(super) async fn update_content_headline(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, headline)): Path<(Uuid, Uuid)>,
    Body(input): Body<HeadlineUpdate>,
) -> ApiResult<Json<HeadlineView>> {
    let Found { txn, project, row } = found(&cx, &caller, id, headline).await?;
    if !is_open_to_change(row.state) {
        return Err(only_before_writing().into());
    }
    let wording = input.headline.as_deref().map(single_spaced);
    let wording = wording.unwrap_or_else(|| row.headline.clone());
    let slug = input.slug.unwrap_or_else(|| row.slug.clone());
    if wording != row.headline || slug != row.slug {
        let (_, gate) = gate(&txn, project, Some(row.id)).await?;
        if let Some(refusal) = gate.refusal(&wording, &slug) {
            return Err(Problem::conflict("headline_refused", refusal.reason).into());
        }
    }
    let mut values = headline::ActiveModel {
        text_key: Set(text_key(&wording)),
        headline: Set(wording),
        slug: Set(slug),
        ..Default::default()
    };
    if let Some(brief) = input.brief {
        values.brief = Set(brief.as_deref().and_then(filled));
    }
    if let Some(prioritized) = input.prioritized {
        values.prioritized = Set(prioritized);
    }
    keep(&cx, txn, &row, values).await
}

/// Put a suggested or declined headline in the writing queue
///
/// Scheduling a scheduled headline changes nothing. A declined headline whose wording or slug is open again under another
/// headline is refused.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/headlines/{headlineId}/schedule",
    operation_id = "scheduleContentHeadline",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
    ),
    responses((status = 200, description = "Successful response.", body = HeadlineView))
)]
pub(super) async fn schedule_content_headline(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, headline)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<HeadlineView>> {
    let Found { txn, row, .. } = found(&cx, &caller, id, headline).await?;
    match row.state {
        HeadlineState::Scheduled => return Ok(Json(row.into())),
        HeadlineState::Suggested | HeadlineState::Declined => {}
        HeadlineState::Writing | HeadlineState::Written => {
            let state = row.state.name();
            let sentence = format!("A {state} headline cannot be scheduled again.");
            return Err(Problem::conflict("headline_not_open", sentence).into());
        }
    }
    let values = headline::ActiveModel {
        state: Set(HeadlineState::Scheduled),
        scheduled_at: Set(Some(cx.now())),
        decided_at: Set(Some(cx.now())),
        ..Default::default()
    };
    keep(&cx, txn, &row, values).await
}

/// Take a suggested or scheduled headline out of the plan
///
/// Declining a declined headline changes nothing. Its wording and slug become free for a new headline.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/headlines/{headlineId}/decline",
    operation_id = "declineContentHeadline",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
    ),
    responses((status = 200, description = "Successful response.", body = HeadlineView))
)]
pub(super) async fn decline_content_headline(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, headline)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<HeadlineView>> {
    let Found { txn, row, .. } = found(&cx, &caller, id, headline).await?;
    if row.state == HeadlineState::Declined {
        return Ok(Json(row.into()));
    }
    if !is_open_to_change(row.state) {
        let state = row.state.name();
        let sentence = format!("A {state} headline cannot be declined.");
        return Err(Problem::conflict("headline_not_open", sentence).into());
    }
    let values = headline::ActiveModel {
        state: Set(HeadlineState::Declined),
        prioritized: Set(false),
        decided_at: Set(Some(cx.now())),
        ..Default::default()
    };
    keep(&cx, txn, &row, values).await
}

/// A headline of the caller, with the transaction it was read in.
struct Found {
    txn: TenantTxn,
    project: ProjectId,
    row: headline::Model,
}

async fn found(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    headline: Uuid,
) -> ApiResult<Found> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    let project = project.id;
    let row = find(&txn, project, headline).await?;
    let row = row.ok_or_else(|| Problem::not_found("Headline was not found."))?;
    Ok(Found { txn, project, row })
}

/// Keeps a change of a headline, or says why it was not kept.
async fn keep(
    cx: &ModuleContext,
    txn: TenantTxn,
    row: &headline::Model,
    values: headline::ActiveModel,
) -> ApiResult<Json<HeadlineView>> {
    let saved = change(&txn, row, values, cx.now()).await?;
    let saved = saved.map_err(not_kept)?;
    txn.commit().await?;
    Ok(Json(saved.into()))
}

pub(super) fn not_kept(why: NotKept) -> Problem {
    match why {
        NotKept::ChangedMeanwhile => Problem::conflict(
            "headline_changed",
            "The headline changed meanwhile. Read it again.",
        ),
        NotKept::Taken => Problem::conflict(
            "headline_taken",
            "Another open headline already uses this wording or slug.",
        ),
    }
}

/// Nobody writes its article yet.
const fn is_open_to_change(state: HeadlineState) -> bool {
    matches!(state, HeadlineState::Suggested | HeadlineState::Scheduled)
}

fn only_before_writing() -> Problem {
    Problem::conflict(
        "headline_not_open",
        "Only a suggested or scheduled headline can change.",
    )
}
