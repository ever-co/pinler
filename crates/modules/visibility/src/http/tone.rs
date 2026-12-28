// SPDX-License-Identifier: Apache-2.0
//! How answers speak of the brand: the score with its interval and change, how many answers are of each tone, the same for
//! each engine, and the clearest passages, each with the answer it stands in.

use std::collections::BTreeMap;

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

use super::answers::{ExcerptView, ToneOfBrand};
use super::overview::{Asked, FigureOverTime, FiguresQuery, before, over_time};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::excerpt::around;
use crate::domain::figures::{Period, tone};
use crate::store::companies::companies_of;
use crate::store::engines::engines_of;
use crate::store::figures::period;
use crate::store::prompts::prompts_of;
use crate::store::quotes::{Quote, quotes};
use crate::tables::kinds::CompanyKind;

/// The passages of each tone.
const MOST_QUOTES: usize = 5;

/// How many answers speak of the brand in each tone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToneSplitView {
    pub(crate) positive: i64,
    pub(crate) neutral: i64,
    pub(crate) mixed: i64,
    pub(crate) negative: i64,
}

impl ToneSplitView {
    fn of(counts: &Period, brand: Uuid) -> Self {
        let mut split = Self::default();
        for company in counts
            .values()
            .filter_map(|pair| pair.companies.get(&brand))
        {
            split.positive += company.positive;
            split.neutral += company.neutral;
            split.mixed += company.mixed;
            split.negative += company.negative;
        }
        split
    }
}

/// How one engine speaks of the brand.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineToneView {
    pub(crate) plugin: String,
    /// The route of the engine, as its plugin names it.
    pub(crate) route: String,
    /// From 0 to 100; empty when it never spoke of the brand.
    pub(crate) tone: Option<FigureOverTime>,
    pub(crate) split: ToneSplitView,
}

/// A passage about the brand.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QuoteView {
    /// The answer it stands in.
    pub(crate) answer_id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) prompt: String,
    pub(crate) route: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) asked_at: OffsetDateTime,
    pub(crate) tone: ToneOfBrand,
    pub(crate) excerpt: ExcerptView,
}

/// How answers speak of the brand.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToneView {
    /// From 0 to 100; empty when no answer speaks of the brand.
    pub(crate) tone: Option<FigureOverTime>,
    pub(crate) split: ToneSplitView,
    /// The engines that answered.
    pub(crate) engines: Vec<EngineToneView>,
    /// The five clearest passages of each tone among the answers still kept, at most one from a prompt with its
    /// variants and translations.
    pub(crate) quotes: Vec<QuoteView>,
}

pub(crate) fn tone_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_tone"))
        .description("Read how answers speak of the brand in a period: the tone score with its interval and change, how many answers are positive, neutral, mixed and negative, the same for each engine, and the clearest passages of each tone with the answer they stand in. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn quote_view(
    quote: &Quote,
    prompts: &BTreeMap<Uuid, String>,
    routes: &BTreeMap<Uuid, String>,
) -> Option<QuoteView> {
    let start = usize::try_from(quote.passage_start).ok()?;
    let end = usize::try_from(quote.passage_end).ok()?;
    Some(QuoteView {
        answer_id: quote.id,
        prompt: prompts.get(&quote.prompt_id)?.clone(),
        prompt_id: quote.prompt_id,
        route: routes.get(&quote.engine_id)?.clone(),
        asked_at: quote.asked_at,
        tone: quote.tone.into(),
        excerpt: around(&quote.text, start, end)?.into(),
    })
}

/// Read how answers speak of the brand
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/tone",
    operation_id = "getVisibilityTone",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The tone.", body = ToneView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_tone(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<ToneView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let brand = companies_of(&txn, project, CompanyKind::Brand).await?;
    let Some(brand) = brand.first().map(|brand| brand.company.id) else {
        return Ok(Json(ToneView {
            tone: None,
            split: ToneSplitView::default(),
            engines: Vec::new(),
            quotes: Vec::new(),
        }));
    };
    let now = period(&txn, project, &filter, days).await?;
    let earlier = period(&txn, project, &filter, before(days)).await?;
    let engines = engines_of(&txn, project).await?;
    let of_engine = |counts: &Period, engine: Uuid| -> Period {
        let own = counts.iter().filter(|(pair, _)| pair.engine == engine);
        own.map(|(pair, counts)| (pair.clone(), counts.clone()))
            .collect()
    };
    let by_engine = engines.iter().filter_map(|engine| {
        let own = of_engine(&now, engine.id);
        let answered: i64 = own.values().map(|pair| pair.answered).sum();
        (answered > 0).then(|| EngineToneView {
            plugin: engine.plugin_id.clone(),
            route: engine.engine_key.clone(),
            tone: over_time(
                tone(&own, brand),
                tone(&of_engine(&earlier, engine.id), brand),
            ),
            split: ToneSplitView::of(&own, brand),
        })
    });
    let by_engine = by_engine.collect();
    let routes = engines
        .iter()
        .map(|one| (one.id, one.engine_key.clone()))
        .collect();
    let known = prompts_of(&txn, project).await?;
    let whole = known
        .iter()
        .map(|prompt| (prompt.id, prompt.parent_id.unwrap_or(prompt.id)))
        .collect();
    let of = (project, brand);
    let quotes = quotes(&txn, of, &filter, days, &whole, MOST_QUOTES).await?;
    let prompts = known.into_iter();
    let prompts = prompts.map(|prompt| (prompt.id, prompt.text)).collect();
    let quotes = quotes
        .into_iter()
        .filter_map(|quote| quote_view(&quote, &prompts, &routes));
    Ok(Json(ToneView {
        tone: over_time(tone(&now, brand), tone(&earlier, brand)),
        split: ToneSplitView::of(&now, brand),
        engines: by_engine,
        quotes: quotes.collect(),
    }))
}
