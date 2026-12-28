// SPDX-License-Identifier: Apache-2.0
//! The overview of a project: how often the answers name the brand, its share of voice, its place and its tone, each with
//! the answers it stands on, its interval and its change from the period before; the parts of the change of visibility;
//! and the same figures of every tracked company, by engine too.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::format_description::well_known::Iso8601;
use time::{Date, Duration};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::figures::{
    self, Figure, Narrowed, Period, Voice, change, coverage, first_place, position, shares, tone,
    visibility,
};
use crate::store::companies::companies_of;
use crate::store::days::stale_between;
use crate::store::engines::engines_of;
use crate::store::figures::{Days, Filter, period};
use crate::tables::kinds::CompanyKind;

/// The days of a period when none is given, today counted.
const USUAL: i64 = 30;
const MOST: i64 = 731;
const BAD_DAYS: &str = "Give the first and the last day as YYYY-MM-DD, the first not after the last, at most two years apart.";
const BAD_ID: &str = "Give ids with commas between them.";

/// Which answers the figures are made of. Every list holds values with commas between them; an empty one leaves all in.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct FiguresQuery {
    /// The first day, `YYYY-MM-DD` in UTC. Without it, `days` says how many there are.
    #[serde(default)]
    pub(crate) from: Option<String>,
    /// How many days up to the last one, when `from` is empty; 30 without it.
    #[serde(default)]
    pub(crate) days: Option<i64>,
    /// The last day, `YYYY-MM-DD` in UTC. Without it, today.
    #[serde(default)]
    pub(crate) to: Option<String>,
    /// Routes of engines, as `listVisibilityEngines` names them.
    #[serde(default)]
    pub(crate) engines: Option<String>,
    /// Ids of prompts; the variants of each come with it.
    #[serde(default)]
    pub(crate) prompts: Option<String>,
    /// Ids of personas.
    #[serde(default)]
    pub(crate) personas: Option<String>,
    #[serde(default)]
    pub(crate) tags: Option<String>,
    /// `learn`, `compare`, `choose` or `use`.
    #[serde(default)]
    pub(crate) intents: Option<String>,
    /// Countries as two letters, such as `DE`.
    #[serde(default)]
    pub(crate) countries: Option<String>,
    /// Only the prompts that name the brand, or only those that do not.
    #[serde(default)]
    pub(crate) branded: Option<bool>,
}

/// The filter and the days of a query.
pub(super) struct Asked {
    pub(super) filter: Filter,
    pub(super) days: Days,
}

impl FiguresQuery {
    pub(super) fn read(&self, today: Date) -> Result<Asked, Problem> {
        let bad = || Problem::new(422, "invalid_period", BAD_DAYS);
        let day = |given: &Option<String>| -> Result<Option<Date>, Problem> {
            let given = given
                .as_deref()
                .map(str::trim)
                .filter(|day| !day.is_empty());
            given
                .map(|day| Date::parse(day, &Iso8601::DATE).map_err(|_| bad()))
                .transpose()
        };
        let to = day(&self.to)?.unwrap_or(today);
        let from = if let Some(from) = day(&self.from)? {
            from
        } else {
            let days = self.days.unwrap_or(USUAL);
            if !(1..=MOST).contains(&days) {
                return Err(bad());
            }
            to.saturating_sub(Duration::days(days - 1))
        };
        if from > to || (to - from).whole_days() >= MOST {
            return Err(bad());
        }
        Ok(Asked {
            filter: Filter {
                engines: words(self.engines.as_deref()),
                prompts: ids(self.prompts.as_deref())?,
                personas: ids(self.personas.as_deref())?,
                tags: words(self.tags.as_deref()),
                intents: words(self.intents.as_deref()),
                countries: words(self.countries.as_deref())
                    .into_iter()
                    .map(|country| country.to_uppercase())
                    .collect(),
                branded: self.branded,
            },
            days: Days { from, to },
        })
    }
}

fn words(given: Option<&str>) -> Vec<String> {
    let words = given.unwrap_or_default().split(',').map(str::trim);
    words
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn ids(given: Option<&str>) -> Result<Vec<Uuid>, Problem> {
    let parsed = words(given).into_iter().map(|word| word.parse());
    parsed
        .collect::<Result<Vec<Uuid>, _>>()
        .map_err(|_| Problem::new(422, "invalid_filter", BAD_ID))
}

/// As many days as the period, right before it.
pub(crate) fn before(days: Days) -> Days {
    let to = days.from.saturating_sub(Duration::DAY);
    Days {
        from: to.saturating_sub(days.to - days.from),
        to,
    }
}

/// One figure. Shares are from 0 to 1, a place starts at 1, and the tone goes from 0 to 100.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FigureOverTime {
    pub(crate) value: f64,
    /// 95 of 100 such intervals hold the true value.
    pub(crate) low: f64,
    pub(crate) high: f64,
    /// The answers it is made of, and the prompts on an engine in a country they belong to.
    pub(crate) answers: i64,
    pub(crate) pairs: usize,
    /// Fewer than 30 answers or 3 pairs: too few to compare.
    pub(crate) few: bool,
    /// The same figure in the period before; empty when it had none.
    pub(crate) before: Option<f64>,
    /// The difference is larger than chance explains, so it may be called a change.
    pub(crate) changed: bool,
}

pub(super) fn over_time(now: Option<Figure>, earlier: Option<Figure>) -> Option<FigureOverTime> {
    let now = now?;
    let moved = earlier.map(|earlier| change(&earlier, &now));
    Some(FigureOverTime {
        value: now.value,
        low: now.low,
        high: now.high,
        answers: now.answers,
        pairs: now.pairs,
        few: now.is_few(),
        before: earlier.map(|earlier| earlier.value),
        changed: moved.is_some_and(|moved| moved.is_clear),
    })
}

/// The figures of one company.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompanyFiguresView {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    /// It is the brand of the project.
    pub(crate) own: bool,
    /// The share of answers that name it, every prompt on every engine weighing the same.
    pub(crate) visibility: Option<FigureOverTime>,
    /// Its share of the mentions of all tracked companies.
    pub(crate) share_of_voice: Option<FigureOverTime>,
    /// The same among the answers that recommend a company.
    pub(crate) share_of_recommendations: Option<FigureOverTime>,
    /// Its mean place among the tracked companies, over the answers that name it.
    pub(crate) position: Option<FigureOverTime>,
    /// How often it comes first in them.
    pub(crate) first_place: Option<FigureOverTime>,
    /// How they speak of it, from 0 to 100.
    pub(crate) tone: Option<FigureOverTime>,
    /// The answers that name it.
    pub(crate) mentions: i64,
    /// The visibility on each engine that answered, in the order of `engines`.
    pub(crate) by_engine: Vec<Option<FigureOverTime>>,
}

/// Where the change of a figure comes from. The four parts add up to the change.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangePartsView {
    /// The same prompts on the same engines in the same countries.
    pub(crate) same: f64,
    /// Engines asked in one of the periods only.
    pub(crate) engines: f64,
    /// Prompts asked in one of the periods only.
    pub(crate) prompts: f64,
    /// A prompt on an engine or in a country with answers in one of the periods only.
    pub(crate) others: f64,
}

/// Where the changes of the brand's four headline figures come from, each in the unit of its figure. Empty for a figure
/// that a period does not have, or that both have on no prompt and engine in common.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangesView {
    pub(crate) visibility: Option<ChangePartsView>,
    pub(crate) share_of_voice: Option<ChangePartsView>,
    pub(crate) position: Option<ChangePartsView>,
    pub(crate) tone: Option<ChangePartsView>,
}

fn changes(before: &Period, after: &Period, brand: Uuid) -> ChangesView {
    let narrowed = Narrowed::to(before, after, brand);
    let split = |figure: &dyn Fn(&Period) -> Option<Figure>| {
        narrowed.parts(figure).map(|parts| ChangePartsView {
            same: parts.same,
            engines: parts.engines,
            prompts: parts.prompts,
            others: parts.others,
        })
    };
    ChangesView {
        visibility: split(&|period| visibility(period, brand)),
        share_of_voice: split(&|period| {
            let share = shares(period, Voice::Named).remove(&brand)?;
            Some(share.figure)
        }),
        position: split(&|period| position(period, brand)),
        tone: split(&|period| tone(period, brand)),
    }
}

/// An engine that answered in the period.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FiguresEngineView {
    pub(crate) id: Uuid,
    pub(crate) plugin: String,
    /// The route, as the plugin names it.
    pub(crate) route: String,
    pub(crate) answers: i64,
}

/// How many samples a period planned, and what came of them.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PeriodView {
    /// The first and the last day, `YYYY-MM-DD` in UTC.
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) planned: i64,
    pub(crate) answered: i64,
    /// The share of the planned samples that were answered; empty when none was planned.
    pub(crate) coverage: Option<f64>,
    /// The share of the asked prompts that name the brand; empty when none was asked.
    pub(crate) branded_share: Option<f64>,
    /// The days of the period whose answers are still to be counted, or to be counted again, for example after an import.
    /// The figures may change until none is left.
    pub(crate) waiting_days: u64,
}

/// The overview of a project for a filter and a period.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OverviewView {
    pub(crate) period: PeriodView,
    /// As many days, right before.
    pub(crate) before: PeriodView,
    /// The brand first, then its competitors, the most visible first.
    pub(crate) companies: Vec<CompanyFiguresView>,
    pub(crate) engines: Vec<FiguresEngineView>,
    /// Empty without a brand.
    pub(crate) change_parts: Option<ChangesView>,
}

pub(crate) fn overview_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_overview"))
        .description("Read how answer engines speak of a project's brand and its competitors in a period: visibility, share of voice, place and tone, each with the answers it stands on, its interval, and whether it changed from the period before. Filter by engines, prompts, tags, personas, intents, countries and days.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Read the figures of a project in a period
///
/// Every figure is made from the daily counts, so it stays when the answers are removed. A figure with fewer than 30
/// answers or 3 pairs is marked, and is never called changed.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/overview",
    operation_id = "getVisibilityOverview",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The figures of the period.", body = OverviewView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_overview(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<OverviewView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let now = period(&txn, project, &filter, days).await?;
    let earlier_days = before(days);
    let earlier = period(&txn, project, &filter, earlier_days).await?;
    let engines = engines_with_answers(&txn, project, &now).await?;
    let companies = companies(&txn, project, &now, &earlier, &engines).await?;
    let brand = companies.iter().find(|one| one.own).map(|one| one.id);
    Ok(Json(OverviewView {
        period: period_view(&txn, project, days, &now).await?,
        before: period_view(&txn, project, earlier_days, &earlier).await?,
        companies,
        engines,
        change_parts: brand.map(|brand| changes(&earlier, &now, brand)),
    }))
}

/// What the overview shows of the brand for a period without a filter.
pub(crate) struct Week {
    pub(crate) answers: i64,
    pub(crate) brand: CompanyFiguresView,
    pub(crate) engines: Vec<FiguresEngineView>,
}

/// The same figures as the overview gives for these days. Nothing without a brand.
pub(crate) async fn week_of(
    txn: &TenantTxn,
    project: Uuid,
    days: Days,
) -> Result<Option<Week>, DbErr> {
    let all = Filter::default();
    let now = period(txn, project, &all, days).await?;
    let earlier = period(txn, project, &all, before(days)).await?;
    let engines = engines_with_answers(txn, project, &now).await?;
    let companies = companies(txn, project, &now, &earlier, &engines).await?;
    let brand = companies.into_iter().find(|one| one.own);
    Ok(brand.map(|brand| Week {
        answers: now.values().map(|pair| pair.answered).sum(),
        brand,
        engines,
    }))
}

async fn period_view(
    txn: &TenantTxn,
    project: Uuid,
    days: Days,
    counts: &Period,
) -> Result<PeriodView, DbErr> {
    let asked: BTreeSet<Uuid> = counts.keys().map(|pair| pair.prompt).collect();
    let branded = crate::store::prompts::branded_of(txn, project).await?;
    Ok(PeriodView {
        from: days.from.to_string(),
        to: days.to.to_string(),
        planned: counts.values().map(|pair| pair.planned).sum(),
        answered: counts.values().map(|pair| pair.answered).sum(),
        coverage: coverage(counts),
        branded_share: figures::part_of(&branded, &asked),
        waiting_days: stale_between(txn, project, days.from, days.to).await?,
    })
}

async fn engines_with_answers(
    txn: &TenantTxn,
    project: Uuid,
    counts: &Period,
) -> Result<Vec<FiguresEngineView>, DbErr> {
    let mut answers: BTreeMap<Uuid, i64> = BTreeMap::new();
    for (pair, counts) in counts {
        *answers.entry(pair.engine).or_default() += counts.answered;
    }
    let engines = engines_of(txn, project).await?.into_iter();
    let engines = engines.filter_map(|engine| {
        let answers = answers
            .get(&engine.id)
            .copied()
            .filter(|count| *count > 0)?;
        Some(FiguresEngineView {
            id: engine.id,
            plugin: engine.plugin_id,
            route: engine.engine_key,
            answers,
        })
    });
    Ok(engines.collect())
}

async fn companies(
    txn: &TenantTxn,
    project: Uuid,
    now: &Period,
    earlier: &Period,
    engines: &[FiguresEngineView],
) -> Result<Vec<CompanyFiguresView>, DbErr> {
    let mut tracked = companies_of(txn, project, CompanyKind::Brand).await?;
    tracked.extend(companies_of(txn, project, CompanyKind::Competitor).await?);
    let voice = (shares(now, Voice::Named), shares(earlier, Voice::Named));
    let recommended = (
        shares(now, Voice::Recommended),
        shares(earlier, Voice::Recommended),
    );
    let on = |period: &Period, engine: Uuid| -> Period {
        let kept = period.iter().filter(|(pair, _)| pair.engine == engine);
        kept.map(|(pair, counts)| (pair.clone(), counts.clone()))
            .collect()
    };
    let by_engine: Vec<(Period, Period)> = engines
        .iter()
        .map(|engine| (on(now, engine.id), on(earlier, engine.id)))
        .collect();
    let mut found: Vec<CompanyFiguresView> = tracked
        .into_iter()
        .map(|read| {
            let id = read.company.id;
            let both = |figure: fn(&Period, Uuid) -> Option<Figure>| {
                over_time(figure(now, id), figure(earlier, id))
            };
            let share = |(now, earlier): &(
                BTreeMap<Uuid, figures::Share>,
                BTreeMap<Uuid, figures::Share>,
            )| {
                let of =
                    |shares: &BTreeMap<Uuid, figures::Share>| shares.get(&id).map(|one| one.figure);
                over_time(of(now), of(earlier))
            };
            CompanyFiguresView {
                id,
                name: read.company.name,
                own: read.company.kind == CompanyKind::Brand,
                visibility: both(visibility),
                share_of_voice: share(&voice),
                share_of_recommendations: share(&recommended),
                position: both(position),
                first_place: both(first_place),
                tone: both(tone),
                mentions: voice.0.get(&id).map_or(0, |one| one.mentions),
                by_engine: by_engine
                    .iter()
                    .map(|(now, earlier)| over_time(visibility(now, id), visibility(earlier, id)))
                    .collect(),
            }
        })
        .collect();
    let seen =
        |one: &CompanyFiguresView| one.visibility.as_ref().map_or(0.0, |figure| figure.value);
    found.sort_by(|one, other| {
        let brand_first = other.own.cmp(&one.own);
        brand_first
            .then(seen(other).total_cmp(&seen(one)))
            .then_with(|| one.name.cmp(&other.name))
    });
    Ok(found)
}
