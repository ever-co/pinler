// SPDX-License-Identifier: Apache-2.0
//! What the engines say of the brand again and again: passages of the same words as one statement, with how many answers
//! make it, on which engines, and a few of them to read.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use sea_orm::ActiveEnum as _;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::answers::ToneOfBrand;
use super::overview::{Asked, FiguresQuery};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::statements::{Passage, statements};
use crate::store::companies::companies_of;
use crate::store::engines::engines_of;
use crate::store::prompts::texts_of;
use crate::store::quotes::{Said, said_of};
use crate::tables::kinds::CompanyKind;

/// The statements in the list, the examples of each, and the passages they are looked for in.
const MOST: usize = 20;
const EXAMPLES: usize = 3;
const READ: u64 = 2_000;

/// A passage that makes a statement.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StatementExampleView {
    pub(crate) answer_id: Uuid,
    pub(crate) prompt: String,
    pub(crate) route: String,
    pub(crate) country: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) asked_at: OffsetDateTime,
    /// The words about the brand.
    pub(crate) text: String,
}

/// What several answers say of the brand.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StatementView {
    /// The tone all of them have; empty where the judge gives none.
    pub(crate) tone: Option<ToneOfBrand>,
    pub(crate) answers: usize,
    pub(crate) prompts: usize,
    /// The routes of the engines that make it, the one that does so most often first.
    pub(crate) routes: Vec<String>,
    /// The latest passages, one for each wording, at most three.
    pub(crate) examples: Vec<StatementExampleView>,
}

/// What the engines say of the brand again and again.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StatementsView {
    /// Those at least two answers make, the most frequent first. At most 20.
    pub(crate) statements: Vec<StatementView>,
    /// The passages they were looked for in: the latest of the period, at most 2,000.
    pub(crate) read: usize,
    /// How many of these no other answer repeats.
    pub(crate) alone: usize,
}

pub(crate) fn statements_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_statements"))
        .description("List what answer engines say of a project's brand again and again: passages of the same words and tone as one statement, with how many answers and prompts make it, on which engines, and up to three examples with the answers they stand in. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The engines of a statement, the most frequent first.
fn routes_of(said: &[&Said], routes: &BTreeMap<Uuid, String>) -> Vec<String> {
    let mut told: BTreeMap<Uuid, usize> = BTreeMap::new();
    for one in said {
        *told.entry(one.engine_id).or_default() += 1;
    }
    let mut told: Vec<(Uuid, usize)> = told.into_iter().collect();
    told.sort_by_key(|(engine, count)| (std::cmp::Reverse(*count), *engine));
    let named = told.iter().filter_map(|(engine, _)| routes.get(engine));
    named.cloned().collect()
}

/// List what the engines say of the brand again and again
///
/// Read from the passages the judge marked. No model is asked.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/statements",
    operation_id = "listVisibilityStatements",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The statements.", body = StatementsView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn list_visibility_statements(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<StatementsView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let mut tracked = companies_of(&txn, project, CompanyKind::Brand).await?;
    let Some(brand) = tracked.first().map(|brand| brand.company.id) else {
        return Ok(Json(StatementsView {
            statements: Vec::new(),
            read: 0,
            alone: 0,
        }));
    };
    tracked.extend(companies_of(&txn, project, CompanyKind::Competitor).await?);
    let names = tracked.into_iter().flat_map(|one| {
        let own = std::iter::once(one.company.name);
        own.chain(one.names)
    });
    let names: Vec<String> = names.collect();
    let said = said_of(&txn, project, brand, &filter, days, READ).await?;
    let tones: Vec<Option<String>> = said
        .iter()
        .map(|one| one.tone.map(|tone| tone.to_value()))
        .collect();
    let passages: Vec<Passage<'_>> = said
        .iter()
        .zip(&tones)
        .map(|(one, tone)| Passage {
            text: &one.passage,
            tone: tone.as_deref(),
        })
        .collect();
    let mut found = statements(&passages, &names);
    let alone = found.iter().filter(|members| members.len() < 2).count();
    found.retain(|members| members.len() > 1);
    found.truncate(MOST);
    let engines = engines_of(&txn, project).await?.into_iter();
    let routes: BTreeMap<Uuid, String> = engines.map(|one| (one.id, one.engine_key)).collect();
    let prompts = texts_of(&txn, said.iter().map(|one| one.prompt_id)).await?;
    let views = found.into_iter().map(|members| {
        let own: Vec<&Said> = members.iter().map(|at| &said[*at]).collect();
        let mut wordings = BTreeSet::new();
        let examples = own
            .iter()
            .filter(|one| wordings.insert(one.passage.to_lowercase()))
            .take(EXAMPLES);
        StatementView {
            tone: own[0].tone.map(ToneOfBrand::from),
            answers: own.len(),
            prompts: own
                .iter()
                .map(|one| one.prompt_id)
                .collect::<BTreeSet<_>>()
                .len(),
            routes: routes_of(&own, &routes),
            examples: examples
                .map(|one| StatementExampleView {
                    answer_id: one.id,
                    prompt: prompts.get(&one.prompt_id).cloned().unwrap_or_default(),
                    route: routes.get(&one.engine_id).cloned().unwrap_or_default(),
                    country: one.country.clone(),
                    asked_at: one.asked_at,
                    text: one.passage.clone(),
                })
                .collect(),
        }
    });
    Ok(Json(StatementsView {
        statements: views.collect(),
        read: said.len(),
        alone,
    }))
}
