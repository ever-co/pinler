// SPDX-License-Identifier: Apache-2.0
//! How settled the sources of each prompt are.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Serialize;
use time::Duration;
use utoipa::ToSchema;
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::stability::{Label, stability};
use crate::store::figures::Days;
use crate::store::prompts::prompts_of;
use crate::store::stability::{ByDay, domains_by_day};

/// The prompts of the list.
const MOST: usize = 100;
/// Only the last days of a long period: a figure takes the last 14 comparisons.
const LOOK_BACK: Duration = Duration::days(60);

/// What the answers of a prompt do with their sources from one day to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SettledView {
    /// The sources change: below 40.
    Open,
    /// About half of them stay: 40 to 69.
    Contested,
    /// Most of them stay: from 70.
    Settled,
}

impl From<Label> for SettledView {
    fn from(label: Label) -> Self {
        match label {
            Label::Open => Self::Open,
            Label::Contested => Self::Contested,
            Label::Settled => Self::Settled,
        }
    }
}

/// How settled the sources of a prompt are. Its variants and translations count with it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PromptStabilityView {
    pub(crate) prompt_id: Uuid,
    pub(crate) prompt: String,
    /// The mean share of cited domains that stay from one day with answers to the next, from 0 to 100.
    pub(crate) stability: f64,
    pub(crate) label: SettledView,
    /// The pairs of days it is made of, at most the last 14.
    pub(crate) compared: usize,
    /// Fewer than three pairs of days.
    pub(crate) few: bool,
}

/// How settled the sources of the prompts of a filter are.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StabilityView {
    /// How many prompts have at least two days with answers; the list holds the first 100: the least settled first, and
    /// those with `few` after all others.
    pub(crate) all: usize,
    pub(crate) prompts: Vec<PromptStabilityView>,
}

pub(crate) fn stability_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_source_stability"))
        .description("Read how settled the cited sources of each prompt of a project are: the mean share of domains that stay from one day with answers to the next, from 0 to 100, with the label open, contested or settled, the least settled first and those with too few days to say last. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The days of variants and translations beside those of the prompt they were made of.
fn with_variants(found: ByDay, whole: &BTreeMap<Uuid, Uuid>) -> ByDay {
    let mut joined = ByDay::new();
    for (prompt, days) in found {
        let of_whole = joined
            .entry(whole.get(&prompt).copied().unwrap_or(prompt))
            .or_default();
        for (day, domains) in days {
            of_whole.entry(day).or_default().extend(domains);
        }
    }
    joined
}

/// Read how settled the sources of each prompt are
///
/// For each day with answers and the next one: the domains both cite, of all that either cites. A figure is the mean of
/// the last 14 such pairs in the last 60 days of the period. Today is left out until it is over, and so is a day on
/// which the engines declined every answer.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/sources/stability",
    operation_id = "getVisibilitySourceStability",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The prompts, the least settled first and those with few days last.", body = StabilityView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_source_stability(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<StabilityView>> {
    let today = day_of(cx.now());
    let Asked { filter, days } = query.read(today)?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    // The answers of today still come: what they do not cite yet would seem lost.
    let to = days.to.min(today.saturating_sub(Duration::DAY));
    let last = Days {
        from: days.from.max(to.saturating_sub(LOOK_BACK)),
        to,
    };
    let known = prompts_of(&txn, project).await?;
    let whole: BTreeMap<Uuid, Uuid> = known
        .iter()
        .map(|one| (one.id, one.parent_id.unwrap_or(one.id)))
        .collect();
    let texts: BTreeMap<Uuid, &str> = known
        .iter()
        .map(|one| (one.id, one.text.as_str()))
        .collect();
    let found = domains_by_day(&txn, project, &filter, last).await?;
    let mut prompts: Vec<PromptStabilityView> = with_variants(found, &whole)
        .into_iter()
        .filter_map(|(prompt, days)| {
            let found = stability(&days)?;
            Some(PromptStabilityView {
                prompt_id: prompt,
                prompt: (*texts.get(&prompt)?).to_owned(),
                stability: found.value,
                label: found.label().into(),
                compared: found.compared,
                few: found.is_few(),
            })
        })
        .collect();
    prompts.sort_by(|one, other| {
        let by_days = one.few.cmp(&other.few);
        by_days
            .then_with(|| one.stability.total_cmp(&other.stability))
            .then_with(|| one.prompt.cmp(&other.prompt))
    });
    let all = prompts.len();
    prompts.truncate(MOST);
    Ok(Json(StabilityView { all, prompts }))
}
