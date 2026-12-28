// SPDX-License-Identifier: Apache-2.0
//! The brand's figures for each prompt, tag, persona, intent, market or engine of a filter, with their points over time.
//! A row holds the same figures as the overview for a filter of that one prompt, tag or market.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::overview::{Asked, FigureOverTime, FiguresQuery, before, over_time};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::days::Pair;
use crate::domain::figures::{Period, Voice, position, shares, tone, visibility};
use crate::domain::trend::{CompanySums, Step, points};
use crate::store::companies::companies_of;
use crate::store::engines::engines_of;
use crate::store::figures::period;
use crate::store::personas::personas_of;
use crate::store::prompts::{prompts_of, tags_of};
use crate::store::trend::{Chart, Part};
use crate::tables::kinds::CompanyKind;

/// What the rows of a breakdown are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum By {
    /// A prompt with its variants and translations.
    #[default]
    Prompt,
    /// A prompt with several tags counts in each of them.
    Tag,
    Persona,
    Intent,
    Country,
    Engine,
}

/// What the rows are.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ByQuery {
    /// `prompt` when empty; else `tag`, `persona`, `intent`, `country` or `engine`.
    #[serde(default)]
    #[param(inline)]
    pub(crate) by: By,
}

/// The brand's figures in one row.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BreakdownRowView {
    /// What the filter of the overview takes for this row: the id of a prompt or persona, a tag, an intent, a country or
    /// the route of an engine.
    pub(crate) key: String,
    /// The text of the prompt or the name of the persona; the key itself for the others.
    pub(crate) name: String,
    /// The prompts with an answer in it.
    pub(crate) prompts: usize,
    pub(crate) answers: i64,
    pub(crate) visibility: Option<FigureOverTime>,
    pub(crate) share_of_voice: Option<FigureOverTime>,
    pub(crate) position: Option<FigureOverTime>,
    pub(crate) tone: Option<FigureOverTime>,
    /// The visibility at each of `points`; empty where no answer stands for it.
    pub(crate) values: Vec<Option<f64>>,
}

/// The rows of a filter.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BreakdownView {
    pub(crate) by: By,
    /// The days of the points, `YYYY-MM-DD` in UTC; Mondays when the period is longer than 90 days.
    pub(crate) points: Vec<String>,
    /// The most visible first, and last the rows whose answers nobody has read for the brand: they have no visibility.
    /// A row without an answer is left out.
    pub(crate) rows: Vec<BreakdownRowView>,
}

pub(crate) fn breakdown_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_breakdown"))
        .description("Read the brand's visibility, share of voice, position and tone for each prompt, tag, persona, intent, country or engine of a period, each with its interval, its change from the period before and its points over time. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The rows each pair counts in, and the name of each.
struct Rows {
    of_prompt: BTreeMap<Uuid, Vec<String>>,
    of_engine: BTreeMap<Uuid, String>,
    names: BTreeMap<String, String>,
    by: By,
}

impl Rows {
    async fn read(txn: &TenantTxn, project: Uuid, by: By) -> Result<Self, DbErr> {
        let mut rows = Self {
            of_prompt: BTreeMap::new(),
            of_engine: BTreeMap::new(),
            names: BTreeMap::new(),
            by,
        };
        match by {
            By::Prompt => {
                for prompt in prompts_of(txn, project).await? {
                    let whole = prompt.parent_id.unwrap_or(prompt.id).to_string();
                    if prompt.parent_id.is_none() {
                        rows.names.insert(whole.clone(), prompt.text);
                    }
                    rows.of_prompt.insert(prompt.id, vec![whole]);
                }
            }
            By::Tag => rows.of_prompt = tags_of(txn, project).await?,
            By::Persona => {
                for persona in personas_of(txn, project).await? {
                    rows.names.insert(persona.id.to_string(), persona.name);
                }
                for prompt in prompts_of(txn, project).await? {
                    let persona = prompt.persona_id.map(|persona| persona.to_string());
                    rows.of_prompt
                        .insert(prompt.id, persona.into_iter().collect());
                }
            }
            By::Intent => {
                for prompt in prompts_of(txn, project).await? {
                    rows.of_prompt
                        .insert(prompt.id, prompt.intent.into_iter().collect());
                }
            }
            By::Country => {}
            By::Engine => {
                let engines = engines_of(txn, project).await?.into_iter();
                rows.of_engine = engines.map(|one| (one.id, one.engine_key)).collect();
            }
        }
        Ok(rows)
    }

    fn of(&self, pair: &Pair) -> Vec<String> {
        match self.by {
            By::Country => vec![pair.country.clone()],
            By::Engine => self.of_engine(pair.engine),
            _ => self.of_prompt(pair.prompt),
        }
    }

    fn of_engine(&self, engine: Uuid) -> Vec<String> {
        self.of_engine.get(&engine).cloned().into_iter().collect()
    }

    fn of_prompt(&self, prompt: Uuid) -> Vec<String> {
        self.of_prompt.get(&prompt).cloned().unwrap_or_default()
    }

    /// The part of a pair the rows are made by.
    const fn part(&self) -> Part {
        match self.by {
            By::Country => Part::Country,
            By::Engine => Part::Engine,
            _ => Part::Prompt,
        }
    }

    /// The visibility of a company in each row at each point. The database adds up the prompts, engines or countries;
    /// a row adds up those that count in it, as each pair is in one of them.
    async fn over_time(
        &self,
        txn: &TenantTxn,
        chart: &Chart<'_>,
        company: Uuid,
    ) -> Result<BTreeMap<(String, Date), CompanySums>, DbErr> {
        let mut found: BTreeMap<(String, Date), CompanySums> = BTreeMap::new();
        for (point, part, sums) in chart.parts(txn, self.part(), company).await? {
            let rows = match (self.by, part.parse()) {
                (By::Country, _) => vec![part],
                (By::Engine, Ok(engine)) => self.of_engine(engine),
                (_, Ok(prompt)) => self.of_prompt(prompt),
                (_, Err(_)) => Vec::new(),
            };
            for row in rows {
                found.entry((row, point)).or_default().add(&sums);
            }
        }
        Ok(found)
    }

    /// The counts of each row.
    fn split(&self, counts: &Period) -> BTreeMap<String, Period> {
        let mut split: BTreeMap<String, Period> = BTreeMap::new();
        for (pair, of_pair) in counts {
            for row in self.of(pair) {
                let row = split.entry(row).or_default();
                row.insert(pair.clone(), of_pair.clone());
            }
        }
        split
    }
}

/// Read the brand's figures by prompt, tag, persona, intent, country or engine
///
/// A row equals the overview with a filter of its key. Small groups stand on few answers and say so.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/breakdown",
    operation_id = "getVisibilityBreakdown",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery, ByQuery),
    responses(
        (status = 200, description = "The rows.", body = BreakdownView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_breakdown(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
    Query(ByQuery { by }): Query<ByQuery>,
) -> ApiResult<Json<BreakdownView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let rows = Rows::read(&txn, project, by).await?;
    let brand = companies_of(&txn, project, CompanyKind::Brand).await?;
    let brand = brand.first().map(|brand| brand.company.id);
    let now = rows.split(&period(&txn, project, &filter, days).await?);
    let mut earlier = rows.split(&period(&txn, project, &filter, before(days)).await?);
    let step = Step::of(days.from, days.to);
    let chart = Chart {
        workspace: txn.scope().workspace().uuid(),
        project,
        filter: &filter,
        days,
    };
    let over_points = match brand {
        Some(brand) => rows.over_time(&txn, &chart, brand).await?,
        None => BTreeMap::new(),
    };
    let points = points(days.from, days.to, step);
    let mut found = Vec::new();
    for (key, counts) in now {
        let answers = counts.values().map(|pair| pair.answered).sum();
        if answers == 0 {
            continue;
        }
        let earlier = earlier.remove(&key).unwrap_or_default();
        let share = |counts: &Period, company: Uuid| {
            shares(counts, Voice::Named)
                .get(&company)
                .map(|one| one.figure)
        };
        let values = points.iter().map(|point| {
            let sums = over_points.get(&(key.clone(), *point));
            sums.and_then(CompanySums::visibility)
        });
        let values = values.collect();
        let answered = counts.iter().filter(|(_, counts)| counts.answered > 0);
        let prompts: BTreeSet<Uuid> = answered.map(|(pair, _)| pair.prompt).collect();
        let both = |figure: &dyn Fn(&Period, Uuid) -> Option<crate::domain::figures::Figure>| {
            over_time(figure(&counts, brand?), figure(&earlier, brand?))
        };
        found.push(BreakdownRowView {
            name: rows.names.get(&key).unwrap_or(&key).clone(),
            prompts: prompts.len(),
            answers,
            visibility: both(&visibility),
            share_of_voice: both(&share),
            position: both(&position),
            tone: both(&tone),
            values,
            key,
        });
    }
    // Below every share, as a row nobody has read is not one of 0 percent.
    let seen = |row: &BreakdownRowView| row.visibility.as_ref().map_or(-1.0, |one| one.value);
    found.sort_by(|one, other| {
        seen(other)
            .total_cmp(&seen(one))
            .then_with(|| one.name.cmp(&other.name))
    });
    Ok(Json(BreakdownView {
        by,
        points: points.iter().map(Date::to_string).collect(),
        rows: found,
    }))
}
