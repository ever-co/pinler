// SPDX-License-Identifier: Apache-2.0
//! The pages worth asking for a mention: answers cite them while they name a competitor and leave the brand out. Each comes
//! with a question it answers and the passage that names the competitor, for whoever writes to its author.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::sources::Owners;
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::sampled::page_key;
use crate::figures_service::citing;

/// The pages of one list.
const MOST: usize = 25;

/// A page to ask for a mention.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageToAskView {
    pub(crate) url: String,
    pub(crate) domain: String,
    /// The prompts whose answers cite it without the brand.
    pub(crate) prompts: usize,
    /// The newest of these answers, with its prompt.
    pub(crate) answer_id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) prompt: String,
    /// What it says of the competitor it names first; empty where no passage is kept.
    pub(crate) passage: Option<String>,
    /// The competitors it names, in its order.
    pub(crate) competitors: Vec<String>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) cited_at: OffsetDateTime,
}

/// The pages of a filter.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PagesToAskView {
    /// How many there are among the latest 500 such answers.
    pub(crate) all: usize,
    /// Those cited for the most prompts first, at most 25.
    pub(crate) pages: Vec<PageToAskView>,
}

pub(crate) fn asking_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_pages_to_ask"))
        .description("List the pages of other sites worth asking for a mention: answers cite them while they name a competitor of the project and leave its brand out. Each has the number of prompts, the newest prompt and the passage that names the competitor. Add one with import_prospects. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// List the pages worth asking for a mention
///
/// Pages of the brand and of its competitors are left out. Read from the answers still kept.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/sources/to-ask",
    operation_id = "listVisibilityPagesToAsk",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The pages.", body = PagesToAskView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn list_visibility_pages_to_ask(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<PagesToAskView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let marked = Owners::read(&txn, project).await?;
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut pages: Vec<PageToAskView> = Vec::new();
    for page in citing(&txn, project, None, &filter, days).await? {
        if marked.of(&page.domain).is_some() {
            continue;
        }
        let key = page_key(&page.url, &page.domain).unwrap_or_else(|| page.url.clone());
        if let Some(place) = places.get(&key) {
            pages[*place].prompts += 1;
            continue;
        }
        places.insert(key, pages.len());
        let named = page.competitors.iter();
        let named = named.filter_map(|id| Some(marked.company(*id)?.name.clone()));
        pages.push(PageToAskView {
            competitors: named.collect(),
            url: page.url,
            domain: page.domain,
            prompts: 1,
            answer_id: page.answer_id,
            prompt_id: page.prompt_id,
            prompt: page.prompt,
            passage: Some(page.passage).filter(|passage| !passage.is_empty()),
            cited_at: page.cited_at,
        });
    }
    let all = pages.len();
    // The newest stay first among pages of as many prompts.
    pages.sort_by_key(|page| std::cmp::Reverse(page.prompts));
    pages.truncate(MOST);
    Ok(Json(PagesToAskView { all, pages }))
}
