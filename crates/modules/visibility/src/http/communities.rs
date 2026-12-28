// SPDX-License-Identifier: Apache-2.0
//! The communities the engines read: which part of a forum the answers cite, and which threads.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::sources::{CitedPageView, Owners, reading_view, share};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::communities::{Community, ForumPage, communities};
use crate::domain::source_kinds::COMMUNITY;
use crate::store::communities::{all_citations, forum_pages};
use crate::store::pages::{PageRow, readings};
use crate::store::sources::domains_cited;

/// The pages of forums the list is made of, the most cited ones.
const MOST_PAGES: usize = 5000;
/// The communities of the list.
const MOST_COMMUNITIES: usize = 50;

/// A community of a forum, or the pages of one that name none.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommunityView {
    /// The domain of the forum.
    pub(crate) site: String,
    /// The community, as in `r/salons`; empty for the pages of the site whose address names none.
    pub(crate) name: Option<String>,
    /// Its pages in the answers, each once an answer.
    pub(crate) citations: i64,
    /// Its share of all citations, from 0 to 1.
    pub(crate) share: f64,
    /// How many of its threads are cited, and the five most cited ones.
    pub(crate) all_threads: usize,
    pub(crate) threads: Vec<CitedPageView>,
}

/// The communities the answers of a filter cite.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommunitiesView {
    /// The citations of all of them.
    pub(crate) citations: i64,
    /// Their share of all citations, from 0 to 1.
    pub(crate) share: f64,
    /// How many there are; the list holds the 50 most cited ones.
    pub(crate) all_communities: usize,
    /// More pages of forums are cited than the 5,000 most cited ones that all of this is counted from.
    pub(crate) most_cited_only: bool,
    pub(crate) communities: Vec<CommunityView>,
}

pub(crate) fn communities_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_communities"))
        .description("List the communities of forums that the answers of a project cite in a period, the most cited first, each with its most cited threads. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn thread(page: ForumPage, readings: &mut HashMap<String, PageRow>) -> CitedPageView {
    CitedPageView {
        url: page.url,
        title: page.title,
        citations: page.citations,
        prompts: page.prompts,
        reading: readings.remove(&page.key).and_then(reading_view),
    }
}

/// List the communities the answers cite
///
/// Read from the addresses of the cited pages: of every site that is a community, and of any other whose address only a
/// forum has. Counted from the answers still kept.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/sources/communities",
    operation_id = "listVisibilityCommunities",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The communities and their threads.", body = CommunitiesView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn list_visibility_communities(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<CommunitiesView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let marked = Owners::read(&txn, project).await?;
    let cited = domains_cited(&txn, project, &filter, days).await?;
    let sites: Vec<String> = cited
        .into_iter()
        .map(|one| one.domain)
        .filter(|domain| marked.kind(domain).0 == COMMUNITY)
        .collect();
    let one_more = MOST_PAGES as u64 + 1;
    let mut pages = forum_pages(&txn, project, &filter, days, &sites, one_more).await?;
    let most_cited_only = pages.len() > MOST_PAGES;
    pages.truncate(MOST_PAGES);
    let pages = pages.into_iter().map(|page| ForumPage {
        site: page.domain,
        key: page.page_key,
        url: page.url,
        title: page.title,
        citations: page.citations,
        prompts: page.prompts,
    });
    let found = communities(pages.collect());
    let all = all_citations(&txn, project, &filter, days).await?;
    let of_all = |citations| share(citations, all).unwrap_or(0.0);
    let citations = found.iter().map(|one| one.citations).sum();
    let all_communities = found.len();
    let listed: Vec<Community> = found.into_iter().take(MOST_COMMUNITIES).collect();
    let threads = listed.iter().flat_map(|one| &one.threads);
    let keys = threads.map(|page| page.key.clone()).collect();
    let mut readings = readings(&txn, project, keys).await?;
    let view = |one: Community| CommunityView {
        share: of_all(one.citations),
        site: one.site,
        name: one.name,
        citations: one.citations,
        all_threads: one.all_threads,
        threads: one
            .threads
            .into_iter()
            .map(|page| thread(page, &mut readings))
            .collect(),
    };
    let communities = listed.into_iter().map(view).collect();
    Ok(Json(CommunitiesView {
        citations,
        share: of_all(citations),
        all_communities,
        most_cited_only,
        communities,
    }))
}
