// SPDX-License-Identifier: Apache-2.0
//! The searches engines ran before they answered: which engines show them, the phrases, and the words they add to the
//! prompts or leave out.

use std::collections::BTreeMap;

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

use super::overview::{Asked as Figures, FiguresQuery};
use super::sources::share;
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::searches::{Asked, Searched, Word, phrases, words};
use crate::store::engines::engines_of;
use crate::store::prompts::prompts_of;
use crate::store::searches::{searches_by_prompt, searches_offered};
use crate::tables::kinds::SearchesState;

/// The phrases of the list, and the words of each list.
const MOST_PHRASES: usize = 200;
const MOST_WORDS: usize = 30;

/// Whether an engine shows the searches behind its answers, counted on the answers still kept.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineSearchesView {
    pub(crate) plugin: String,
    pub(crate) route: String,
    pub(crate) answers: i64,
    /// The answers that show their searches; some of them ran none.
    pub(crate) shown: i64,
    /// The answers whose engine searches and does not say for what.
    pub(crate) hidden: i64,
    /// The answers of an engine without a search.
    pub(crate) not_offered: i64,
}

/// A phrase engines searched for.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchPhraseView {
    /// In small letters without accents and signs, so one phrase written twice counts once.
    pub(crate) phrase: String,
    pub(crate) answers: i64,
    pub(crate) prompts: usize,
    /// How many of these answers were read for the brand: none without a brand, and never one the engine declined.
    pub(crate) read: i64,
    /// How many of these answers name the brand.
    pub(crate) naming_brand: i64,
    /// The same as a share of the ones read, from 0 to 1; none while none of them is read.
    pub(crate) brand_rate: Option<f64>,
}

/// A word, and for how many prompts.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchWordView {
    pub(crate) word: String,
    pub(crate) prompts: usize,
}

/// The searches behind the answers of a filter.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchesView {
    pub(crate) engines: Vec<EngineSearchesView>,
    /// How many phrases there are; the list holds the 200 behind most answers.
    pub(crate) all_phrases: usize,
    pub(crate) phrases: Vec<SearchPhraseView>,
    /// The words engines add to the prompts, the 30 of most prompts.
    pub(crate) added: Vec<SearchWordView>,
    /// The words of the prompts in none of their phrases, the 30 of most prompts.
    pub(crate) left_out: Vec<SearchWordView>,
}

pub(crate) fn searches_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_searches"))
        .description("Read what engines searched for before they answered the prompts of a project in a period: which engines show their searches, the phrases with their answers, prompts and how often those answers name the brand, and the words engines add to the prompts or leave out. An engine that hides its searches is counted as hiding them, not as searching for nothing. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn word_views(words: Vec<Word>) -> Vec<SearchWordView> {
    let most = words.into_iter().take(MOST_WORDS);
    most.map(|one| SearchWordView {
        word: one.word,
        prompts: one.prompts,
    })
    .collect()
}

/// Read what engines searched for
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/searches",
    operation_id = "getVisibilitySearches",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The searches.", body = SearchesView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_searches(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<SearchesView>> {
    let Figures { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let searched: Vec<Searched> = searches_by_prompt(&txn, project, &filter, days)
        .await?
        .into_iter()
        .map(|one| Searched {
            prompt: one.prompt_id,
            phrase: one.query_key,
            answers: one.answers,
            read: one.read,
            naming_brand: one.naming_brand,
        })
        .collect();
    let prompts = prompts_of(&txn, project).await?;
    let asked: BTreeMap<Uuid, Asked<'_>> = prompts
        .iter()
        .map(|prompt| {
            let asked = Asked {
                text: &prompt.text,
                language: &prompt.language,
            };
            (prompt.id, asked)
        })
        .collect();
    let mut offers: BTreeMap<Uuid, [i64; 3]> = BTreeMap::new();
    for one in searches_offered(&txn, project, &filter, days).await? {
        let place = match one.searches_state {
            SearchesState::Shown => 0,
            SearchesState::Hidden => 1,
            SearchesState::NotOffered => 2,
        };
        offers.entry(one.engine_id).or_default()[place] += one.answers;
    }
    let engines = engines_of(&txn, project).await?;
    let engines = engines.into_iter().filter_map(|engine| {
        let [shown, hidden, not_offered] = *offers.get(&engine.id)?;
        Some(EngineSearchesView {
            plugin: engine.plugin_id,
            route: engine.engine_key,
            answers: shown + hidden + not_offered,
            shown,
            hidden,
            not_offered,
        })
    });
    let all = phrases(&searched);
    let (added, left_out) = words(&searched, &asked);
    Ok(Json(SearchesView {
        engines: engines.collect(),
        all_phrases: all.len(),
        phrases: all
            .into_iter()
            .take(MOST_PHRASES)
            .map(|one| SearchPhraseView {
                brand_rate: share(one.naming_brand, one.read),
                phrase: one.text,
                answers: one.answers,
                read: one.read,
                prompts: one.prompts,
                naming_brand: one.naming_brand,
            })
            .collect(),
        added: word_views(added),
        left_out: word_views(left_out),
    }))
}
