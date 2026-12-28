// SPDX-License-Identifier: Apache-2.0
//! The public listing badge of a project: an image for a README that says on how many sites the product is listed,
//! and the page of evidence it leads to. Both are public on purpose and name only the product and its live listings.

use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_projects_api::ProjectId;
use sea_orm::{ColumnTrait as _, DbErr, EntityTrait as _, PaginatorTrait as _, QueryFilter as _};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::report::report_lines;
use super::{Opened, open};
use crate::badge_image::image;
use crate::links::{self, BADGE_UNAVAILABLE, NewLink};
use crate::profiles;
use crate::report::EvidenceLine;
use crate::tables::entry;
use crate::tables::kinds::{LinkUse, State as EntryState};
use crate::views::ProductLine;

/// How long a browser or a README host may keep the image: five minutes, so a badge turned off or given a new id stops
/// showing soon after, as the tools say.
pub(super) const IMAGE_KEPT: &str = "public, max-age=300";
/// The image runs nothing and loads nothing.
pub(super) const IMAGE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'";

/// The sentence of a project without a profile.
const NO_PROFILE: &str = "Save the product profile before turning on its badge.";

pub(crate) fn status_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_listing_badge"))
        .no_outside_text()
        .description("Say whether the product's public listing badge is on. The badge image is the workspace address followed by /listed/{badgeId}/badge.svg, and the page that proves each listing is /listed/{badgeId}.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn enable_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("enable_listing_badge"))
        .undone_by(Undo::by(ToolName::from_static("disable_listing_badge")))
        .no_outside_text()
        .description("Turn on a public badge for a README or a website that says on how many sites the product is listed. Anyone can then read the product's name, kind and summary and, for each listed entry, its destination, address and dates; drafts and closed entries stay private. Calling it again gives the badge a new address and the previous image stops working at once. Ask the person first. A program with a key is always refused: the person then turns the badge on in Pinler.")
        .hints(ToolHints::writes().destructive(true).idempotent(false).open_world(false))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
        .a_person_decides(
            Decision::new("Turns on a public badge: anyone can then read the product's name and summary and where it is listed. A badge that is on gets a new address, and its old image stops working.")
                .read_by(ToolName::from_static("get_product_profile"))
                .shows("Product", "name"),
        )
}

pub(crate) fn disable_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("disable_listing_badge"))
        .no_outside_text()
        .description("Turn off the public listing badge at once. Every place that shows its image shows a broken image until it is removed.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// Whether the badge is on, with its public id.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ListingBadge)]
pub(crate) struct BadgeView {
    enabled: bool,
    /// Public, null while the badge is off.
    #[schema(required = true, pattern = "^plb_[A-Za-z0-9_-]{22}$")]
    badge_id: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    created_at: Option<OffsetDateTime>,
}

impl BadgeView {
    const OFF: Self = Self {
        enabled: false,
        badge_id: None,
        created_at: None,
    };
}

/// What anyone the badge reaches may read.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ListingBadgeEvidence)]
pub(crate) struct EvidenceView {
    product: ProductLine,
    /// Entries in the listed state, the number the badge shows.
    #[schema(minimum = 0)]
    listed: u64,
    entries: Vec<EvidenceLine>,
}

/// The public id of a badge.
#[derive(Debug, Clone, serde::Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Path)]
pub(crate) struct BadgePath {
    /// The public id of a listing badge.
    #[param(pattern = "^plb_[A-Za-z0-9_-]{22}$")]
    badge_id: String,
}

/// Say whether the product's public listing badge is on
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/badge",
    operation_id = "getListingBadge",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = BadgeView))
)]
pub(crate) async fn get_listing_badge(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<BadgeView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    has_profile(&txn, project).await?;
    let found = links::find(&txn, project, LinkUse::Badge).await?;
    txn.rollback().await?;
    let view = found.map_or(BadgeView::OFF, |row| BadgeView {
        enabled: true,
        badge_id: Some(row.secret),
        created_at: Some(row.created_at),
    });
    Ok(Json(view))
}

/// Turn on the public listing badge, or replace its address
///
/// Returns a public id. Anyone who has it can read the badge image at /v1/shared/listing-badges/{badgeId}/badge.svg
/// and, at /v1/shared/listing-badges/{badgeId}, the product's name, kind and summary with each listed entry's
/// destination and address. Calling it again replaces the id, and the previous image stops answering at once.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/badge",
    operation_id = "enableListingBadge",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 201, description = "The badge, with its new id.", body = BadgeView))
)]
pub(crate) async fn enable_listing_badge(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<(StatusCode, Json<BadgeView>)> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    has_profile(&txn, project).await?;
    let badge = links::badge_id()?;
    let new = NewLink {
        kind: LinkUse::Badge,
        secret: badge,
        expires_at: None,
    };
    let row = links::replace(&cx, &txn, caller.workspace.id, project, new).await?;
    txn.commit().await?;
    let view = BadgeView {
        enabled: true,
        badge_id: Some(row.secret),
        created_at: Some(row.created_at),
    };
    Ok((StatusCode::CREATED, Json(view)))
}

/// Turn off the public listing badge at once
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/submissions/badge",
    operation_id = "disableListingBadge",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = BadgeView))
)]
pub(crate) async fn disable_listing_badge(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<BadgeView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    has_profile(&txn, project).await?;
    links::remove(&txn, project, LinkUse::Badge).await?;
    txn.commit().await?;
    Ok(Json(BadgeView::OFF))
}

/// Read the live listings behind a public listing badge
///
/// Public, since the badge sits in a README. It names the product and its entries in the listed state, with no
/// draft, declined or removed entry. An unknown badge and one that was turned off or replaced answer 404 alike.
#[utoipa::path(
    get,
    path = "/v1/shared/listing-badges/{badgeId}",
    operation_id = "getListingBadgeEvidence",
    tag = "Submissions",
    params(BadgePath, Paging),
    responses((status = 200, description = "Successful response.", body = EvidenceView))
)]
pub(crate) async fn get_listing_badge_evidence(
    State(cx): State<ModuleContext>,
    Path(path): Path<BadgePath>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<EvidenceView>> {
    let Badged { txn, project } = badged(&cx, &path.badge_id).await?;
    let Some(profile) = profiles::find(&txn, project).await? else {
        return Err(unavailable());
    };
    let listed = listed_count(&txn, project).await?;
    let lines = report_lines(&cx, &txn, project, paging.into(), Some(EntryState::Listed)).await?;
    txn.rollback().await?;
    Ok(Json(EvidenceView {
        product: ProductLine::of(&profile),
        listed,
        entries: lines.into_iter().map(EvidenceLine::of).collect(),
    }))
}

/// Draw the public listing badge
///
/// An SVG saying on how many sites the product is listed. Browsers and README hosts may keep it for an hour.
#[utoipa::path(
    get,
    path = "/v1/shared/listing-badges/{badgeId}/badge.svg",
    operation_id = "getListingBadgeImage",
    tag = "Submissions",
    params(BadgePath),
    responses((status = 200, description = "The badge.", content_type = "image/svg+xml", body = String))
)]
pub(crate) async fn get_listing_badge_image(
    State(cx): State<ModuleContext>,
    Path(path): Path<BadgePath>,
) -> ApiResult<Response> {
    let Badged { txn, project } = badged(&cx, &path.badge_id).await?;
    let listed = listed_count(&txn, project).await?;
    txn.rollback().await?;
    let headers = [(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")];
    Ok((headers, image(listed)).into_response())
}

/// The project of a badge, with a transaction in its workspace.
pub(super) struct Badged {
    pub(super) txn: TenantTxn,
    pub(super) project: ProjectId,
}

/// Finds the project of a badge. An id of the wrong form, unknown, replaced or turned off reads alike.
async fn badged(cx: &ModuleContext, badge: &str) -> ApiResult<Badged> {
    find_badge(cx, badge).await?.ok_or_else(unavailable)
}

/// The project of a live badge, or nothing when the id has the wrong form, is unknown, was replaced or turned off.
pub(super) async fn find_badge(cx: &ModuleContext, badge: &str) -> ApiResult<Option<Badged>> {
    if !links::is_badge_id(badge) {
        return Ok(None);
    }
    let Some(row) = links::owner_of(cx, LinkUse::Badge, badge).await? else {
        return Ok(None);
    };
    let scope = TenantScope::for_workspace(WorkspaceId(row.workspace_id));
    let txn = cx.txn(&scope).await?;
    Ok(Some(Badged {
        txn,
        project: ProjectId::from(row.project_id),
    }))
}

pub(super) fn unavailable() -> ApiError {
    Problem::not_found(BADGE_UNAVAILABLE).into()
}

/// How many entries of the project are listed: the number the badge shows.
pub(super) async fn listed_count(txn: &TenantTxn, project: ProjectId) -> Result<u64, DbErr> {
    entry::Entity::find()
        .filter(entry::Column::ProjectId.eq(project.uuid()))
        .filter(entry::Column::State.eq(EntryState::Listed))
        .count(txn.conn())
        .await
}

/// Refuses a project without a profile, which a badge needs.
async fn has_profile(txn: &TenantTxn, project: ProjectId) -> ApiResult<()> {
    if profiles::find(txn, project).await?.is_none() {
        return Err(Problem::not_found(NO_PROFILE).into());
    }
    Ok(())
}
