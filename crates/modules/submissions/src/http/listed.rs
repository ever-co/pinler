// SPDX-License-Identifier: Apache-2.0
//! The addresses a listing badge hands out: the image a README loads and the page of evidence it leads to. The server
//! writes both itself, so they need no session, no script and no app, and a badge that is off answers not found.

use axum::extract::{Path, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderName, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ever_pinler_http::{ApiResult, PublicPages};
use ever_pinler_module_api::ModuleContext;

use super::badge::{Badged, IMAGE_KEPT, IMAGE_POLICY, find_badge, listed_count, unavailable};
use super::report::{Window, report_lines};
use crate::badge_image::image;
use crate::listed_page::{Listings, PAGE_POLICY, badge_off_page, listed_page};
use crate::profiles;
use crate::report::EvidenceLine;
use crate::tables::kinds::State as EntryState;

/// How many listings one read gives, as the old page read them.
const READ_SIZE: u64 = 200;

/// The two addresses, which the tools and the badge code give out.
pub(crate) fn pages() -> PublicPages<ModuleContext> {
    PublicPages::default()
        .page("/listed/{badge_id}", get(listed))
        .page("/listed/{badge_id}/badge.svg", get(badge_image))
}

/// Where the product is listed, for a reader who followed the badge. Search engines are asked to keep away.
async fn listed(
    State(cx): State<ModuleContext>,
    Path(badge_id): Path<String>,
) -> ApiResult<Response> {
    let Some(Badged { txn, project }) = find_badge(&cx, &badge_id).await? else {
        return Ok(page(StatusCode::NOT_FOUND, badge_off_page()));
    };
    let Some(profile) = profiles::find(&txn, project).await? else {
        return Ok(page(StatusCode::NOT_FOUND, badge_off_page()));
    };
    let listed = listed_count(&txn, project).await?;
    let mut lines = Vec::new();
    let mut offset = 0;
    loop {
        let window = Window {
            limit: READ_SIZE,
            offset,
        };
        let read = report_lines(&cx, &txn, project, window, Some(EntryState::Listed)).await?;
        let full = u64::try_from(read.len()).is_ok_and(|count| count == READ_SIZE);
        lines.extend(read.into_iter().map(EvidenceLine::of));
        if !full {
            break;
        }
        offset += READ_SIZE;
    }
    txn.rollback().await?;
    let listings = Listings {
        name: &profile.name,
        summary: &profile.summary,
        listed,
        lines: &lines,
    };
    Ok(page(StatusCode::OK, listed_page(&listings)))
}

/// The image of the badge, with the headers of the operation that draws it.
async fn badge_image(
    State(cx): State<ModuleContext>,
    Path(badge_id): Path<String>,
) -> ApiResult<Response> {
    let Some(Badged { txn, project }) = find_badge(&cx, &badge_id).await? else {
        return Err(unavailable());
    };
    let listed = listed_count(&txn, project).await?;
    txn.rollback().await?;
    let headers = [
        (CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
        (CACHE_CONTROL, IMAGE_KEPT),
        (CONTENT_SECURITY_POLICY, IMAGE_POLICY),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, image(listed)).into_response())
}

fn page(status: StatusCode, markup: String) -> Response {
    let headers = [
        (CONTENT_TYPE, "text/html; charset=utf-8"),
        (CACHE_CONTROL, "no-store"),
        (CONTENT_SECURITY_POLICY, PAGE_POLICY),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (HeaderName::from_static("x-robots-tag"), "noindex, nofollow"),
    ];
    (status, headers, markup).into_response()
}
