// SPDX-License-Identifier: Apache-2.0
//! Reading the person's own page for the badge or link back a destination wants.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa::openapi::Object;
use uuid::Uuid;

use super::entries::{conflict, not_found};
use super::{Opened, open};
use crate::catalogue::{destinations, playbook};
use crate::entries::find;
use crate::link_back::{self, LinkBack, NOT_ASKED, NOT_ON_THIS_PLAN, Shown};
use crate::profiles;
use crate::views::words;

pub(crate) fn link_back_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("check_submission_link_back"))
        .changes(super::shown::entry("Looks for the link back of this entry."))
        .description("Read a page of the product's own website for the badge or link back the destination of an entry wants, and keep what it shows on the entry. Without url it reads the page read last, or the home page of the product. While the link is there Pinler reads the page once a day, and a link that goes away raises the alert link-back-missing. It reads the page as the server sends it, so a link that a script adds is not seen. get_destination says in terms.backlink what the destination wants.")
        .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(true))
        .rename(Member::path("id"), "projectId")
}

/// The page to read.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SubmissionLinkBackInput)]
pub(crate) struct LinkBackInput {
    /// The https address of the page of the product's website that carries the badge or the link. Left out: the page
    /// read last, or the website of the product.
    #[schema(min_length = 12, max_length = 2000, format = Uri)]
    url: Option<String>,
}

fn shown() -> Object {
    words(&Shown::WORDS)
}

/// The link the page gives the destination.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionLinkBackLink)]
pub(crate) struct LinkView {
    href: String,
    /// Its rel words, such as nofollow.
    rel: Vec<String>,
}

/// What the page showed.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionLinkBack)]
pub(crate) struct LinkBackView {
    /// The page that was read.
    url: String,
    /// found: it links to the destination; missing: it does not; gone: the page is not there; unreadable: it could
    /// not be read, so nobody can tell.
    #[schema(schema_with = shown)]
    state: String,
    #[schema(required = true)]
    link: Option<LinkView>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    checked_at: OffsetDateTime,
}

impl LinkBackView {
    fn of(read: LinkBack, checked_at: OffsetDateTime) -> Self {
        let link = read.link.map(|link| LinkView {
            href: link.href,
            rel: link.rel,
        });
        Self {
            url: read.url,
            state: read.shown.word().to_owned(),
            link,
            checked_at,
        }
    }
}

/// Read the product's own page for the badge or link back a destination wants
///
/// Reads one page of the product's website for a link to the destination and keeps what it shows in the entry's
/// history when it is new. While the link is there the page is read once a day; when it goes away the history says so
/// and the alert link-back-missing is raised. The page is read as the server sends it, so a link that a script adds is
/// not seen. Refused where the destination asks for no badge or link back.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/link-back",
    operation_id = "checkSubmissionLinkBack",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    request_body = LinkBackInput,
    responses((status = 200, description = "What the page showed.", body = LinkBackView))
)]
pub(crate) async fn check_submission_link_back(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
    Body(input): Body<LinkBackInput>,
) -> ApiResult<Json<LinkBackView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    let last = link_back::last(&txn, row.id).await?;
    let profile = profiles::find(&txn, project).await?;
    txn.rollback().await?;
    let catalogue = destinations(&cx)?;
    let destination = playbook(&catalogue, &row.destination_id)?;
    if !link_back::is_asked(&destination, None) {
        return Err(conflict(NOT_ASKED).into());
    }
    if !link_back::is_asked(&destination, row.plan.as_deref()) {
        return Err(conflict(NOT_ON_THIS_PLAN).into());
    }
    let website = profile.and_then(|profile| profile.website_url);
    let (url, website) = link_back::page_to_read(input.url, last.as_ref(), website)?;
    let outbound = cx.outbound_for(&TenantScope::of(&caller));
    let read = link_back::read(&outbound, url, &website, &destination.url).await;
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    link_back::keep(&cx, &txn, &row, last.as_ref(), &read).await?;
    txn.commit().await?;
    Ok(Json(LinkBackView::of(read, cx.now())))
}
