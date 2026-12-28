// SPDX-License-Identifier: Apache-2.0
//! The catalog of destinations: searched and read one by one.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_destination_api::{DestinationKind, Playbook};
use ever_pinler_destinations::compare_names;
use ever_pinler_http::{ApiResult, Paging, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};

use crate::catalogue::{destinations, playbook};
use crate::views::{DestinationLookup, DestinationSearch, DestinationSummaryView, DestinationView};

/// Why a list tool names the defaults of its pages.
pub(crate) const PAGES: &str = "The defaults of the pages stand in the schema now; without them an agent gets the first page as before.";

pub(crate) fn search_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("search_destinations"))
        .description("Search the catalog of curated lists, registries, directories and launch platforms, with how each one takes entries.")
        .hints(ToolHints::reads())
        .rename(Member::query("q"), "query")
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(crate) fn lookup_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_destination"))
        .description("Read one destination with its full playbook: target file, entry format, requirements and rules.")
        .hints(ToolHints::reads())
        .rename(Member::query("id"), "destinationId")
        .differs(
            "destinationId",
            "The operation answers an id it does not know with the old sentence, so the tool no longer refuses one first.",
        )
}

/// Whether a playbook has this text in its id, name, description or topics, without case.
fn mentions(playbook: &Playbook, needle: &str) -> bool {
    let description = playbook.description.as_deref().unwrap_or_default();
    let fields = [playbook.id.as_str(), playbook.name.as_str(), description];
    let topics = playbook.topics.iter().map(String::as_str);
    let mut all = fields.into_iter().chain(topics);
    all.any(|field| field.to_lowercase().contains(needle))
}

/// Search the destination catalog
#[utoipa::path(
    get,
    path = "/v1/destinations",
    operation_id = "searchDestinations",
    tag = "Submissions",
    params(Paging, DestinationSearch),
    responses((status = 200, description = "Successful response.", body = Vec<DestinationSummaryView>))
)]
pub(crate) async fn search_destinations(
    State(cx): State<ModuleContext>,
    SignedIn(_caller): SignedIn,
    Query(paging): Query<Paging>,
    Query(search): Query<DestinationSearch>,
) -> ApiResult<Json<Vec<DestinationSummaryView>>> {
    let kind = match search.kind.as_deref() {
        Some(word) => Some(DestinationKind::parse(word).ok_or_else(unknown_kind)?),
        None => None,
    };
    let needle = search.q.as_deref().map_or_default(str::trim);
    let needle = needle.to_lowercase();
    let catalogue = destinations(&cx)?;
    let now = cx.now();
    let mut found: Vec<&Playbook> = catalogue.all().iter().collect();
    found.retain(|playbook| kind.is_none_or(|kind| playbook.kind == kind));
    found.retain(|playbook| needle.is_empty() || mentions(playbook, &needle));
    found.sort_by(|one, other| compare_names(&one.name, &other.name));
    let offset = usize::try_from(paging.offset()).unwrap_or(usize::MAX);
    let limit = usize::try_from(paging.limit()).unwrap_or(usize::MAX);
    let page = found.into_iter().skip(offset).take(limit);
    let summaries = page.map(|playbook| DestinationSummaryView::of(playbook, now));
    Ok(Json(summaries.collect()))
}

fn unknown_kind() -> ever_pinler_core::problem::Problem {
    ever_pinler_core::problem::Problem::bad_request(crate::refusals::UNKNOWN_KIND)
}

/// Read one destination with its full playbook
#[utoipa::path(
    get,
    path = "/v1/destinations/lookup",
    operation_id = "getDestination",
    tag = "Submissions",
    params(DestinationLookup),
    responses((status = 200, description = "Successful response.", body = DestinationView))
)]
pub(crate) async fn get_destination(
    State(cx): State<ModuleContext>,
    SignedIn(_caller): SignedIn,
    Query(lookup): Query<DestinationLookup>,
) -> ApiResult<Json<DestinationView>> {
    let catalogue = destinations(&cx)?;
    let found = playbook(&catalogue, &lookup.id)?;
    Ok(Json(DestinationView::of(&found, cx.now())))
}
