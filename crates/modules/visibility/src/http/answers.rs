// SPDX-License-Identifier: Apache-2.0
//! The answers behind the figures: a list to search, filter and sort, and one answer with everything that came with it.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use sea_orm::ActiveEnum;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::excerpt::{Excerpt, around, beginning, place_of};
use crate::store::browse::{Browsed, Order, Place, Told, Wanted, browse, told_of};
use crate::store::companies::companies_of;
use crate::store::engines::engines_of;
use crate::store::export::{Whole, whole};
use crate::store::prompts::texts_of;
use crate::tables::kinds::{CompanyKind, ExtraKind, Tone};

const USUAL: u64 = 25;
const MOST: u64 = 100;
/// The longest text to look for.
const LONGEST: usize = 200;
const BAD_CURSOR: &str = "Give the cursor exactly as the page before gave it, with the same order.";
const BAD_LIMIT: &str = "A page holds 1 to 100 answers.";
const BAD_TEXT: &str = "Look for at most 200 characters.";
const NO_ANSWER: &str = "This project has no such answer.";

/// What an answer does with the brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ToldOfBrand {
    Named,
    NotNamed,
    /// The engine declined to answer.
    Refused,
    /// It says that it does not know the brand.
    KnowsNothing,
    /// Nobody has read it for the brand yet, so no figure of the brand counts it.
    NotRead,
}

impl From<ToldOfBrand> for Told {
    fn from(told: ToldOfBrand) -> Self {
        match told {
            ToldOfBrand::Named => Self::Named,
            ToldOfBrand::NotNamed => Self::NotNamed,
            ToldOfBrand::Refused => Self::Refused,
            ToldOfBrand::KnowsNothing => Self::KnowsNothing,
            ToldOfBrand::NotRead => Self::NotRead,
        }
    }
}

impl From<Told> for ToldOfBrand {
    fn from(told: Told) -> Self {
        match told {
            Told::Named => Self::Named,
            Told::NotNamed => Self::NotNamed,
            Told::Refused => Self::Refused,
            Told::KnowsNothing => Self::KnowsNothing,
            Told::NotRead => Self::NotRead,
        }
    }
}

/// How an answer speaks of the brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ToneOfBrand {
    Positive,
    Neutral,
    Mixed,
    Negative,
}

impl From<ToneOfBrand> for Tone {
    fn from(tone: ToneOfBrand) -> Self {
        match tone {
            ToneOfBrand::Positive => Self::Positive,
            ToneOfBrand::Neutral => Self::Neutral,
            ToneOfBrand::Mixed => Self::Mixed,
            ToneOfBrand::Negative => Self::Negative,
        }
    }
}

impl From<Tone> for ToneOfBrand {
    fn from(tone: Tone) -> Self {
        match tone {
            Tone::Positive => Self::Positive,
            Tone::Neutral => Self::Neutral,
            Tone::Mixed => Self::Mixed,
            Tone::Negative => Self::Negative,
        }
    }
}

/// Which answers come first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AnswersOrder {
    #[default]
    Newest,
    LeastPositive,
}

/// Which answers, beside the filter of the figures.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct AnswersQuery {
    /// Words that stand in the answer exactly so. Small and large letters count as the same.
    #[serde(default)]
    pub(crate) text: Option<String>,
    /// What the answer does with the brand.
    #[serde(default)]
    #[param(inline)]
    pub(crate) told: Option<ToldOfBrand>,
    /// How it speaks of the brand.
    #[serde(default)]
    #[param(inline)]
    pub(crate) tone: Option<ToneOfBrand>,
    /// `newest`, or `least_positive` for the answers that speak worst of the brand.
    #[serde(default)]
    #[param(inline)]
    pub(crate) order: Option<AnswersOrder>,
    /// `next` of the page before; the first page when empty.
    #[serde(default)]
    pub(crate) cursor: Option<String>,
    /// The most answers of the page, 1 to 100; 25 when empty.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
}

/// A piece of an answer; `marked` is what it is shown for, and may be empty.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExcerptView {
    pub(crate) before: String,
    pub(crate) marked: String,
    pub(crate) after: String,
}

impl From<Excerpt> for ExcerptView {
    fn from(piece: Excerpt) -> Self {
        Self {
            before: piece.before,
            marked: piece.marked,
            after: piece.after,
        }
    }
}

/// One answer of the list.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswerRowView {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) prompt: String,
    pub(crate) plugin: String,
    /// The route of the engine, as its plugin names it.
    pub(crate) route: String,
    pub(crate) country: String,
    pub(crate) language: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) asked_at: OffsetDateTime,
    pub(crate) told: ToldOfBrand,
    pub(crate) recommended: bool,
    pub(crate) tone: Option<ToneOfBrand>,
    /// The place of the brand among the companies it names.
    pub(crate) position: Option<i32>,
    /// Around the words looked for, else around what it says of the brand, else its beginning.
    pub(crate) excerpt: ExcerptView,
}

/// A page of answers.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswersView {
    pub(crate) answers: Vec<AnswerRowView>,
    /// Where the next page starts; empty after the last one.
    pub(crate) next: Option<String>,
}

fn excerpt_of(row: &Browsed, words: Option<&str>) -> Excerpt {
    let found = words.and_then(|words| place_of(&row.text, words));
    let passage = || {
        let start = usize::try_from(row.passage_start?).ok()?;
        let end = usize::try_from(row.passage_end?).ok()?;
        Some((start, end))
    };
    found
        .or_else(passage)
        .and_then(|(start, end)| around(&row.text, start, end))
        .unwrap_or_else(|| beginning(&row.text))
}

/// A place as a cursor: the rank, the microseconds of its time, and its id.
fn cursor_of(place: Place) -> String {
    let micros = place.received_at.unix_timestamp_nanos() / 1000;
    format!("{}.{micros}.{}", place.rank, place.id)
}

fn place_at(cursor: &str) -> Option<Place> {
    let mut parts = cursor.splitn(3, '.');
    let (rank, micros, id) = (parts.next()?, parts.next()?, parts.next()?);
    let nanos = micros.parse::<i128>().ok()?.checked_mul(1000)?;
    Some(Place {
        rank: rank.parse().ok()?,
        received_at: OffsetDateTime::from_unix_timestamp_nanos(nanos).ok()?,
        id: id.parse().ok()?,
    })
}

pub(crate) fn answers_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_answers"))
        .description("Search the stored answers of a project: by exact words, by what they do with the brand (named, not named, refused, knows nothing, not read yet), by tone, and by the filter of the figures. Each row has the prompt, engine, market, time and the passage; read one whole with get_visibility_answer.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// List the answers behind the figures
///
/// The same filter as the overview, so the answers are the ones it counts as answered, while they are kept. An empty
/// answer is left out here as there. An answer nobody has read yet is listed as `not_read`, and no figure of a company
/// counts it.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/answers",
    operation_id = "listVisibilityAnswers",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery, AnswersQuery),
    responses(
        (status = 200, description = "A page of answers.", body = AnswersView),
        (status = 422, description = "The days, an id, the cursor, the limit or the words do not read.")
    )
)]
pub(crate) async fn list_visibility_answers(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(figures): Query<FiguresQuery>,
    Query(query): Query<AnswersQuery>,
) -> ApiResult<Json<AnswersView>> {
    let Asked { filter, days } = figures.read(day_of(cx.now()))?;
    let words = query.text.as_deref().map(str::trim);
    let words = words.filter(|words| !words.is_empty());
    if words.is_some_and(|words| words.chars().count() > LONGEST) {
        return Err(Problem::new(422, "invalid_text", BAD_TEXT).into());
    }
    let most = query.limit.unwrap_or(USUAL);
    if !(1..=MOST).contains(&most) {
        return Err(Problem::new(422, "invalid_limit", BAD_LIMIT).into());
    }
    let after = match query.cursor.as_deref().filter(|cursor| !cursor.is_empty()) {
        None => None,
        Some(cursor) => {
            Some(place_at(cursor).ok_or_else(|| Problem::new(422, "invalid_cursor", BAD_CURSOR))?)
        }
    };
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let brand = companies_of(&txn, project, CompanyKind::Brand).await?;
    let wanted = Wanted {
        project,
        brand: brand.first().map(|brand| brand.company.id),
        filter: &filter,
        days,
        words,
        told: query.told.map(Told::from),
        tone: query.tone.map(Tone::from),
        order: match query.order.unwrap_or_default() {
            AnswersOrder::Newest => Order::Newest,
            AnswersOrder::LeastPositive => Order::LeastPositive,
        },
        after,
        most: most + 1,
    };
    let mut rows = browse(&txn, &wanted).await?;
    let shown = usize::try_from(most).unwrap_or(usize::MAX);
    let more = rows.len() > shown;
    rows.truncate(shown);
    let next = rows
        .last()
        .filter(|_| more)
        .map(|last| cursor_of(last.place()));
    let engines: BTreeMap<Uuid, (String, String)> = engines_of(&txn, project)
        .await?
        .into_iter()
        .map(|engine| (engine.id, (engine.plugin_id, engine.engine_key)))
        .collect();
    let prompts = texts_of(&txn, rows.iter().map(|row| row.prompt_id)).await?;
    let answers = rows.iter().map(|row| {
        let (plugin, route) = engines.get(&row.engine_id).cloned().unwrap_or_default();
        AnswerRowView {
            id: row.id,
            prompt_id: row.prompt_id,
            prompt: prompts.get(&row.prompt_id).cloned().unwrap_or_default(),
            plugin,
            route,
            country: row.country.clone(),
            language: row.language.clone(),
            asked_at: row.asked_at,
            told: row.told().into(),
            recommended: row.recommended.unwrap_or_default(),
            tone: row.tone.map(ToneOfBrand::from),
            position: row.position,
            excerpt: excerpt_of(row, words).into(),
        }
    });
    Ok(Json(AnswersView {
        answers: answers.collect(),
        next,
    }))
}

/// What an answer does with one tracked company.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RulingView {
    pub(crate) company: String,
    /// It is the brand of the project.
    pub(crate) own: bool,
    /// `named`, `not_named`, `other_meaning`, `other_company`, `knows_nothing`, or `unjudged` while no judge has ruled.
    pub(crate) state: String,
    pub(crate) recommended: bool,
    pub(crate) tone: Option<ToneOfBrand>,
    pub(crate) position: Option<i32>,
    /// Where the passage stands in the text, in characters, up to before the end.
    pub(crate) passage_start: Option<i32>,
    pub(crate) passage_end: Option<i32>,
}

/// A page an answer cites.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitedView {
    pub(crate) url: String,
    pub(crate) domain: String,
    pub(crate) title: Option<String>,
}

/// A sponsored block or a product card inside an answer.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtraView {
    pub(crate) title: String,
    pub(crate) url: Option<String>,
    pub(crate) price: Option<String>,
}

/// One answer, exactly as it came, with what came with it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswerView {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) prompt: String,
    pub(crate) plugin: String,
    pub(crate) route: String,
    /// The version of the model, when the engine says it.
    pub(crate) model: Option<String>,
    pub(crate) country: String,
    pub(crate) language: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) asked_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) received_at: OffsetDateTime,
    pub(crate) text: String,
    /// `plain`, `markdown` or `html`.
    pub(crate) format: String,
    /// What it does with the brand.
    pub(crate) told: ToldOfBrand,
    /// `shown`, `hidden` or `not_offered`: whether the engine says what it searched for.
    pub(crate) searches_state: String,
    pub(crate) searches: Vec<String>,
    pub(crate) rulings: Vec<RulingView>,
    pub(crate) sources: Vec<CitedView>,
    pub(crate) sponsored: Vec<ExtraView>,
    pub(crate) products: Vec<ExtraView>,
}

fn view_of(whole: Whole) -> AnswerView {
    let Whole { answer, engine, .. } = whole;
    let of_brand = whole
        .verdicts
        .iter()
        .find(|(company, _)| company.kind == CompanyKind::Brand);
    let own = of_brand.map(|(_, verdict)| verdict.state);
    let mut rulings: Vec<RulingView> = whole
        .verdicts
        .into_iter()
        .map(|(company, verdict)| RulingView {
            company: company.name,
            own: company.kind == CompanyKind::Brand,
            state: verdict.state.to_value(),
            recommended: verdict.recommended,
            tone: verdict.tone.map(ToneOfBrand::from),
            position: verdict.position,
            passage_start: verdict.passage_start,
            passage_end: verdict.passage_end,
        })
        .collect();
    rulings.sort_by(|one, other| {
        let brand_first = other.own.cmp(&one.own);
        brand_first
            .then_with(|| place_or_last(one).cmp(&place_or_last(other)))
            .then_with(|| one.company.cmp(&other.company))
    });
    let extra = |one: crate::tables::answers::answer_extra::Model| ExtraView {
        title: one.title,
        url: one.url,
        price: one.price,
    };
    let (products, sponsored): (Vec<_>, Vec<_>) = whole
        .extras
        .into_iter()
        .partition(|one| one.kind == ExtraKind::Product);
    AnswerView {
        id: answer.id,
        prompt_id: answer.prompt_id,
        prompt: whole.prompt,
        plugin: engine.plugin_id,
        route: engine.engine_key,
        model: answer.model_version,
        country: answer.country,
        language: answer.language,
        asked_at: answer.asked_at,
        received_at: answer.received_at,
        text: answer.text,
        format: answer.format.to_value(),
        told: told_of(answer.refused, own).into(),
        searches_state: answer.searches_state.to_value(),
        searches: whole.searches.into_iter().map(|one| one.query).collect(),
        rulings,
        sources: whole
            .citations
            .into_iter()
            .map(|one| CitedView {
                url: one.url,
                domain: one.domain,
                title: one.title,
            })
            .collect(),
        sponsored: sponsored.into_iter().map(extra).collect(),
        products: products.into_iter().map(extra).collect(),
    }
}

fn place_or_last(ruling: &RulingView) -> i32 {
    ruling.position.unwrap_or(i32::MAX)
}

pub(crate) fn answer_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_answer"))
        .description("Read one stored answer whole: its text as it came, the prompt, engine, market and time, what it does with each tracked company and where, the searches behind it, the pages it cites, and its sponsored blocks and product cards.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("answer"), "answerId")
}

/// Read one answer
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/answers/{answer}",
    operation_id = "getVisibilityAnswer",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("answer" = Uuid, Path, description = "The answer.")
    ),
    responses(
        (status = 200, description = "The answer.", body = AnswerView),
        (status = 404, description = "The project has no such answer.")
    )
)]
pub(crate) async fn get_visibility_answer(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, answer)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<AnswerView>> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let found = whole(&txn, project, answer).await?;
    let found = found.ok_or_else(|| Problem::new(404, "not_found", NO_ANSWER))?;
    Ok(Json(view_of(found)))
}
