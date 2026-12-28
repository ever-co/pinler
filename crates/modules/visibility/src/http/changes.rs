// SPDX-License-Identifier: Apache-2.0
//! The sources that are new against the period before, and those that answers no longer cite.

use std::collections::{BTreeMap, HashMap};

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

use super::overview::{Asked, FiguresQuery, before};
use super::sources::{CitedPageView, Owners};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::changes::only_here;
use crate::store::changes::{Moved, pages_moved};
use crate::store::pages::{PageRow, readings};
use crate::store::retention::is_kept_from;
use crate::store::sources::{DomainSum, domains_cited};

/// The domains, and the pages, of a list.
const MOST: usize = 50;

/// A domain on one side of the comparison only.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MovedDomainView {
    pub(crate) domain: String,
    /// The tracked company it belongs to.
    pub(crate) company: Option<String>,
    /// It is the brand's own.
    pub(crate) own: bool,
    /// Its citations in the period that has it.
    pub(crate) citations: i64,
    pub(crate) prompts: i64,
}

/// The sources one of the two periods has and the other has not.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MovedSourcesView {
    /// How many domains there are; the list holds the 50 most cited ones.
    pub(crate) all_domains: usize,
    pub(crate) domains: Vec<MovedDomainView>,
    /// How many pages there are; the list holds the 50 most cited ones. Empty unless `pagesCompared`.
    pub(crate) all_pages: u64,
    pub(crate) pages: Vec<CitedPageView>,
}

/// What is new and what is gone.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceChangesView {
    /// Both periods have citations. Without, there is nothing to compare and the lists are empty.
    pub(crate) compared: bool,
    /// The answers of both periods are all still kept, so their pages are compared too. Pages are read from the answers
    /// themselves: once those of the period before leave, every page would seem new.
    pub(crate) pages_compared: bool,
    /// Cited by at least two answers now and by none in the period before.
    pub(crate) new: MovedSourcesView,
    /// Cited by at least two answers in the period before and by none now.
    pub(crate) dropped: MovedSourcesView,
}

pub(crate) fn changes_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_source_changes"))
        .description("List the domains and pages that the answers of a project began to cite, and those they no longer cite, against the period of the same length before: at least two answers on one side and none on the other. Pages are left out, with pagesCompared false, once answers of the period before are no longer kept. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

impl MovedSourcesView {
    fn of(
        domains: &[&DomainSum],
        moved: Moved,
        marked: &Owners,
        readings: &mut HashMap<String, PageRow>,
    ) -> Self {
        let named = domains.iter().take(MOST).map(|one| {
            let owner = marked.of(&one.domain);
            MovedDomainView {
                domain: one.domain.clone(),
                company: owner.map(|owner| owner.name.clone()),
                own: owner.is_some_and(|owner| owner.own),
                citations: one.citations,
                prompts: one.prompts,
            }
        });
        Self {
            all_domains: domains.len(),
            domains: named.collect(),
            all_pages: moved.all,
            pages: moved
                .pages
                .into_iter()
                .map(|page| CitedPageView::of(page, readings))
                .collect(),
        }
    }
}

/// The domains of one period that the other has not.
fn only_in<'a>(these: &'a [DomainSum], others: &[DomainSum]) -> Vec<&'a DomainSum> {
    let others: BTreeMap<&str, i64> = others
        .iter()
        .map(|one| (one.domain.as_str(), one.answers))
        .collect();
    let elsewhere = |domain: &str| others.get(domain).copied().unwrap_or(0);
    these
        .iter()
        .filter(|one| only_here(one.answers, elsewhere(&one.domain)))
        .collect()
}

/// List the sources that are new and those that are gone
///
/// Against the period of the same length right before. A source counts from its second answer. Domains are compared for
/// every day there is, pages only while the answers of both periods are kept.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/sources/changes",
    operation_id = "listVisibilitySourceChanges",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "What is new and what is gone.", body = SourceChangesView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn list_visibility_source_changes(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<SourceChangesView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let marked = Owners::read(&txn, project).await?;
    let earlier_days = before(days);
    let now = domains_cited(&txn, project, &filter, days).await?;
    let earlier = domains_cited(&txn, project, &filter, earlier_days).await?;
    let none = || MovedSourcesView::of(&[], Moved::default(), &marked, &mut HashMap::new());
    if now.is_empty() || earlier.is_empty() {
        return Ok(Json(SourceChangesView {
            compared: false,
            pages_compared: false,
            new: none(),
            dropped: none(),
        }));
    }
    let pages_compared = is_kept_from(&txn, project, earlier_days.from).await?;
    let (new, dropped) = if pages_compared {
        pages_moved(&txn, project, &filter, days, earlier_days, MOST as u64).await?
    } else {
        Default::default()
    };
    let pages = new.pages.iter().chain(&dropped.pages);
    let keys = pages.map(|page| page.page_key.clone()).collect();
    let mut read = readings(&txn, project, keys).await?;
    let (began, ended) = (only_in(&now, &earlier), only_in(&earlier, &now));
    Ok(Json(SourceChangesView {
        compared: true,
        pages_compared,
        new: MovedSourcesView::of(&began, new, &marked, &mut read),
        dropped: MovedSourcesView::of(&ended, dropped, &marked, &mut read),
    }))
}
