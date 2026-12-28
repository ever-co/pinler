// SPDX-License-Identifier: Apache-2.0
//! The data feed: flat rows for data pipelines and spreadsheets, page by page. One feed gives the answers in the order
//! they were stored, with the rows of their verdicts and links; the other gives the counts of each day that is over.
//! A cursor stays good: the same one gives the same rows, and the last one brings what came since.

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
use time::format_description::well_known::Iso8601;
use time::{Date, Duration, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::days::Pair;
use crate::store::export::Whole;
use crate::store::feed::{CompanyOfDay, DayPlace, days_after, stored_after};
use crate::tables::days::day_pair;
use crate::tables::kinds::CompanyKind;

const USUAL: u64 = 100;
const MOST: u64 = 500;
/// How long an answer is stored before the feed gives it. Whatever stores answers is done with a batch within this
/// time, so no answer appears before one that was given already.
const SETTLED: Duration = Duration::minutes(15);
const BAD_CURSOR: &str = "Give the cursor exactly as the page before gave it.";
const BAD_LIMIT: &str = "A page holds 1 to 500 rows.";

/// Which page of a feed.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct FeedQuery {
    /// `next` of the page before; the first page when empty.
    #[serde(default)]
    pub(crate) cursor: Option<String>,
    /// The most rows of the first list of the page, 1 to 500; 100 when empty.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
}

impl FeedQuery {
    fn most(&self) -> Result<u64, Problem> {
        let limit = self.limit.unwrap_or(USUAL);
        if (1..=MOST).contains(&limit) {
            return Ok(limit);
        }
        Err(Problem::new(422, "invalid_limit", BAD_LIMIT))
    }

    /// The cursor, when there is one: `?cursor=` asks for the first page, as a request without it does.
    fn cursor(&self) -> Option<&str> {
        self.cursor.as_deref().filter(|cursor| !cursor.is_empty())
    }

    /// The place the cursor names.
    fn after<T>(&self, read: impl FnOnce(&str) -> Option<T>) -> Result<Option<T>, Problem> {
        let Some(cursor) = self.cursor() else {
            return Ok(None);
        };
        let place = read(cursor).ok_or_else(|| Problem::new(422, "invalid_cursor", BAD_CURSOR))?;
        Ok(Some(place))
    }
}

/// What came of a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FeedAnswerState {
    /// It was answered, and the answer was read for the companies it names.
    Read,
    /// It was answered, and nobody reads the answer: the project has no brand yet.
    NotRead,
    /// The engine declined to answer. Nobody reads that, so it has no verdicts.
    Refused,
    /// The engine answered without a word. It has no verdicts either.
    Empty,
}

impl FeedAnswerState {
    const fn of(whole: &Whole) -> Self {
        let answer = &whole.answer;
        if matches!(answer.refused, Some(true)) {
            Self::Refused
        } else if answer.text.is_empty() {
            Self::Empty
        } else if answer.derived_version > 0 || !whole.verdicts.is_empty() {
            Self::Read
        } else {
            Self::NotRead
        }
    }
}

/// An answer.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswerRow {
    pub(crate) id: Uuid,
    pub(crate) state: FeedAnswerState,
    pub(crate) prompt_id: Uuid,
    pub(crate) prompt: String,
    /// The engine and its route.
    pub(crate) engine: String,
    pub(crate) country: String,
    pub(crate) language: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) asked_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) received_at: OffsetDateTime,
    /// `sampled` by Pinler, or `imported` from another source.
    pub(crate) source: String,
    pub(crate) model_version: Option<String>,
    /// Whether the engine declined; empty when it does not say.
    pub(crate) refused: Option<bool>,
    /// `shown`, `hidden` or `not_offered`.
    pub(crate) searches: String,
    pub(crate) text: String,
    /// What the supplier says it cost, in millionths of a US dollar.
    pub(crate) cost_micros: Option<i64>,
}

/// What an answer does with a company.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VerdictRow {
    pub(crate) answer_id: Uuid,
    pub(crate) company_id: Uuid,
    pub(crate) company: String,
    /// It is the brand of the project.
    pub(crate) own: bool,
    /// `named`, or `unjudged` when its name stands there and no judge has ruled; else `not_named`, `knows_nothing`,
    /// `other_meaning` or `other_company`.
    pub(crate) state: String,
    pub(crate) recommended: bool,
    pub(crate) tone: Option<String>,
    /// Its place among the companies the answer names, from 1.
    pub(crate) position: Option<i32>,
    pub(crate) mentions: i32,
    pub(crate) judge: String,
}

/// A link of an answer.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitationRow {
    pub(crate) answer_id: Uuid,
    /// Its place among the links of the answer.
    pub(crate) position: i32,
    /// The address without wrappers and tracking.
    pub(crate) url: String,
    pub(crate) domain: String,
    pub(crate) title: Option<String>,
}

/// A page of the feed of answers.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FeedView {
    /// The next answers, in the order they were stored.
    pub(crate) answers: Vec<AnswerRow>,
    /// Their verdicts.
    pub(crate) verdicts: Vec<VerdictRow>,
    /// Their links.
    pub(crate) citations: Vec<CitationRow>,
    /// Keep it: it gives what comes after this page, today or later. Empty only while there is no answer at all.
    pub(crate) next: Option<String>,
    /// There is more to read now.
    pub(crate) more: bool,
}

/// The samples of a prompt on an engine in a country on a day.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DayRow {
    /// The day, `YYYY-MM-DD` in UTC.
    pub(crate) day: String,
    pub(crate) prompt_id: Uuid,
    pub(crate) engine_id: Uuid,
    pub(crate) country: String,
    pub(crate) planned: i32,
    /// Every answer that came back, those the engine declined among them.
    pub(crate) answered: i32,
    /// The answers that were read for the companies they name.
    pub(crate) read: i32,
    pub(crate) refused: i32,
    pub(crate) empty: i32,
    pub(crate) not_checked: i32,
}

/// What the answers of such a day did with a company they were read for.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DayCompanyRow {
    /// The day, `YYYY-MM-DD` in UTC.
    pub(crate) day: String,
    pub(crate) prompt_id: Uuid,
    pub(crate) engine_id: Uuid,
    pub(crate) country: String,
    pub(crate) company_id: Uuid,
    /// The answers that were read for it. Its visibility is `named` divided by this number, over the days of a period,
    /// and then the mean over its prompts, engines and countries.
    pub(crate) read: i32,
    pub(crate) named: i32,
    pub(crate) recommended: i32,
    pub(crate) knows_nothing: i32,
    /// The answers that give it a place, and the sum of those places.
    pub(crate) placed: i32,
    pub(crate) position_sum: i64,
    pub(crate) first_places: i32,
    pub(crate) positive: i32,
    pub(crate) neutral: i32,
    pub(crate) mixed: i32,
    pub(crate) negative: i32,
}

/// A page of the feed of days.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DayFeedView {
    /// The next counts, the earliest day first.
    pub(crate) days: Vec<DayRow>,
    /// What those answers did with each company they were read for, named or not.
    pub(crate) companies: Vec<DayCompanyRow>,
    /// Keep it: it gives what comes after this page, today or later. Empty only while no day was counted.
    pub(crate) next: Option<String>,
    /// There is more to read now.
    pub(crate) more: bool,
}

fn iso(day: Date) -> String {
    day.to_string()
}

fn day_place(cursor: &str) -> Option<DayPlace> {
    let mut parts = cursor.split('.');
    let day = Date::parse(parts.next()?, &Iso8601::DATE).ok()?;
    let pair = Pair {
        prompt: parts.next()?.parse().ok()?,
        engine: parts.next()?.parse().ok()?,
        country: parts.next()?.to_owned(),
    };
    parts.next().is_none().then_some((day, pair))
}

fn day_cursor(row: &day_pair::Model) -> String {
    format!(
        "{}.{}.{}.{}",
        row.day, row.prompt_id, row.engine_id, row.country
    )
}

impl FeedView {
    fn of(found: Vec<Whole>, cursor: Option<&str>, more: bool) -> Self {
        let mut view = Self {
            answers: Vec::with_capacity(found.len()),
            verdicts: Vec::new(),
            citations: Vec::new(),
            next: found
                .last()
                .map(|whole| whole.answer.id.to_string())
                .or_else(|| cursor.map(str::to_owned)),
            more,
        };
        for whole in found {
            let state = FeedAnswerState::of(&whole);
            let answer = whole.answer;
            view.verdicts.extend(
                whole
                    .verdicts
                    .into_iter()
                    .map(|(company, verdict)| VerdictRow {
                        answer_id: answer.id,
                        company_id: company.id,
                        company: company.name,
                        own: company.kind == CompanyKind::Brand,
                        state: verdict.state.to_value(),
                        recommended: verdict.recommended,
                        tone: verdict.tone.map(|tone| tone.to_value()),
                        position: verdict.position,
                        mentions: verdict.mention_count,
                        judge: verdict.judge_version,
                    }),
            );
            view.citations
                .extend(whole.citations.into_iter().map(|link| CitationRow {
                    answer_id: answer.id,
                    position: link.position,
                    url: link.url,
                    domain: link.domain,
                    title: link.title,
                }));
            view.answers.push(AnswerRow {
                id: answer.id,
                state,
                prompt_id: answer.prompt_id,
                prompt: whole.prompt,
                engine: whole.engine.engine_key,
                country: answer.country,
                language: answer.language,
                asked_at: answer.asked_at,
                received_at: answer.received_at,
                source: answer.source.to_value(),
                model_version: answer.model_version,
                refused: answer.refused,
                searches: answer.searches_state.to_value(),
                text: answer.text,
                cost_micros: answer.reported_cost,
            });
        }
        view
    }
}

impl From<day_pair::Model> for DayRow {
    fn from(row: day_pair::Model) -> Self {
        Self {
            day: iso(row.day),
            prompt_id: row.prompt_id,
            engine_id: row.engine_id,
            country: row.country,
            planned: row.planned,
            answered: row.answered,
            read: row.read,
            refused: row.refused,
            empty: row.empty,
            not_checked: row.not_checked,
        }
    }
}

impl From<CompanyOfDay> for DayCompanyRow {
    fn from(row: CompanyOfDay) -> Self {
        let (day, pair) = row.place;
        Self {
            day: iso(day),
            prompt_id: pair.prompt,
            engine_id: pair.engine,
            country: pair.country,
            company_id: row.company,
            read: row.read,
            named: row.counts.named,
            recommended: row.counts.recommended,
            knows_nothing: row.counts.knows_nothing,
            placed: row.counts.placed,
            position_sum: row.counts.position_sum,
            first_places: row.counts.first_places,
            positive: row.counts.positive,
            neutral: row.counts.neutral,
            mixed: row.counts.mixed,
            negative: row.counts.negative,
        }
    }
}

pub(crate) fn feed_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("read_visibility_feed"))
        .description("Read the stored answers of a project as flat rows for a data pipeline, in the order they were stored: a page of answers, each with its state (read, not_read, refused or empty), with the rows of their verdicts on each company and of their links. Keep `next`: it brings what was stored since.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn day_feed_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("read_visibility_day_feed"))
        .description("Read the daily counts of a project as flat rows for a data pipeline: for each day that is over, prompt, engine and country the samples planned and answered, and for each tracked company how many answers were read, name it, recommend it, and in which tone. Keep `next`: it brings the days since.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Read the answers as a data feed
///
/// Flat rows in the order the answers were stored, each once it was read for the companies it names. An answer the
/// engine declined or left empty is there too, with that state and without verdicts. A new answer appears about a
/// quarter of an hour after it came in. The same cursor gives the same answers.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/feed",
    operation_id = "readVisibilityFeed",
    params(("id" = Uuid, Path, description = "The project."), FeedQuery),
    responses(
        (status = 200, description = "The next rows.", body = FeedView),
        (status = 422, description = "The cursor or the limit is not one.")
    )
)]
pub(crate) async fn read_visibility_feed(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FeedQuery>,
) -> ApiResult<Json<FeedView>> {
    let most = query.most()?;
    let after = query.after(|cursor| cursor.parse::<Uuid>().ok())?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let (found, more) = stored_after(&txn, project, after, cx.now() - SETTLED, most).await?;
    Ok(Json(FeedView::of(found, query.cursor(), more)))
}

/// Read the daily counts as a data feed
///
/// Flat rows of every day that is over, the earliest first. A day is over once each sample of it ended, each answer was
/// read and the day was counted; a day that is not holds back the days after it. The counts of a day that was given
/// change when its answers are read again, for example with a new name of the brand, or when answers of it are imported
/// later; start again without a cursor to take those over.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/feed/days",
    operation_id = "readVisibilityDayFeed",
    params(("id" = Uuid, Path, description = "The project."), FeedQuery),
    responses(
        (status = 200, description = "The next rows.", body = DayFeedView),
        (status = 422, description = "The cursor or the limit is not one.")
    )
)]
pub(crate) async fn read_visibility_day_feed(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FeedQuery>,
) -> ApiResult<Json<DayFeedView>> {
    let most = query.most()?;
    let after = query.after(day_place)?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let (days, companies) = days_after(&txn, project, after, day_of(cx.now()), most).await?;
    Ok(Json(DayFeedView {
        next: days
            .last()
            .map(day_cursor)
            .or_else(|| query.cursor().map(str::to_owned)),
        more: u64::try_from(days.len()).is_ok_and(|count| count == most),
        days: days.into_iter().map(Into::into).collect(),
        companies: companies.into_iter().map(Into::into).collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_of_days_reads_back_and_another_text_does_not() {
        let id = Uuid::from_u128(7);
        let cursor = format!("2026-12-01.{id}.{id}.US");
        let (day, pair) = day_place(&cursor).expect("a place");
        assert_eq!(
            format!("{day}.{}.{}.{}", pair.prompt, pair.engine, pair.country),
            cursor
        );
        for wrong in [
            "",
            "2026-12-01",
            "2026-13-01.x.y.US",
            &format!("{cursor}.more"),
        ] {
            assert!(day_place(wrong).is_none(), "{wrong}");
        }
    }
}
