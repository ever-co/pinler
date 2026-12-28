// SPDX-License-Identifier: Apache-2.0
//! The trend of a measure: the brand and the four competitors closest to it, a value a day, or a week when the chart is
//! longer than 90 days.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::trend::{PointSums, Step, points};
use crate::store::companies::companies_of;
use crate::store::days::settings_between;
use crate::store::trend::{Chart, Charted, Sums};
use crate::tables::kinds::{CompanyKind, SettingKind};

/// The competitors a trend shows beside the brand.
const CLOSEST: usize = 4;

/// What a trend shows of each company.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Measure {
    /// The share of answers that name it.
    #[default]
    Visibility,
    /// Its share of the mentions of all tracked companies.
    ShareOfVoice,
    /// Its mean place in the answers that name it; 1 is first.
    Position,
    /// How they speak of it, from 0 to 100.
    Tone,
}

impl Measure {
    /// The value of a company at a point.
    fn at(self, point: &PointSums, company: Uuid) -> Option<f64> {
        match self {
            Self::Visibility => point.visibility(company),
            Self::ShareOfVoice => point.share_of_voice(company),
            Self::Position => point.position(company),
            Self::Tone => point.tone(company),
        }
    }
}

/// What the trend shows.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct MeasureQuery {
    /// The visibility when empty.
    #[serde(default)]
    #[param(inline)]
    pub(crate) measure: Measure,
}

/// One company over the points of the trend.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrendCompanyView {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    /// It is the brand of the project.
    pub(crate) own: bool,
    /// A value for each point; empty where no answer stands for it.
    pub(crate) values: Vec<Option<f64>>,
}

/// One point of a trend.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrendPointView {
    /// The day, or the Monday of the week, `YYYY-MM-DD` in UTC.
    pub(crate) day: String,
    /// The answers it stands on: those that were read.
    pub(crate) answers: i64,
    /// The pairs without a read answer then that keep their last ones. A pair keeps them for four days.
    pub(crate) kept_pairs: i64,
    /// What a person changed on that day, or in that week, so that the stored answers were read again.
    pub(crate) changed: Vec<ChangedSetting>,
}

/// What was changed about how the answers of a project are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ChangedSetting {
    /// The companies, or names of them.
    Names,
    /// Whose a domain is, and no name.
    Domains,
    /// Who judges what an answer says.
    Judge,
}

impl From<SettingKind> for ChangedSetting {
    fn from(kind: SettingKind) -> Self {
        match kind {
            SettingKind::Names => Self::Names,
            SettingKind::Domains => Self::Domains,
            SettingKind::Judge => Self::Judge,
        }
    }
}

/// A measure over time.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrendView {
    pub(crate) measure: Measure,
    /// `day`, or `week` over more than 90 days.
    #[schema(value_type = String)]
    pub(crate) step: &'static str,
    pub(crate) points: Vec<TrendPointView>,
    /// The brand first, then the competitors closest to it over the whole period.
    pub(crate) companies: Vec<TrendCompanyView>,
}

pub(crate) fn trend_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_trend"))
        .description("Read how one measure of a project's brand and its four closest competitors moved over a period: visibility, share of voice, position or tone, a point a day, or a week over more than 90 days, and on which days names, domains or the judge changed. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Read a measure over time
///
/// A prompt on an engine that was not asked on a day keeps its last answers for four days, and is counted in
/// `keptPairs`; after that it leaves the chart. The figures of the overview never keep answers. A point says in `changed`
/// when names, domains or the judge changed: the stored answers were read again then, also those of the days before.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/trend",
    operation_id = "getVisibilityTrend",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery, MeasureQuery),
    responses(
        (status = 200, description = "The points and the companies.", body = TrendView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_trend(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
    Query(MeasureQuery { measure }): Query<MeasureQuery>,
) -> ApiResult<Json<TrendView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let brand = companies_of(&txn, project, CompanyKind::Brand).await?;
    let competitors = companies_of(&txn, project, CompanyKind::Competitor).await?;
    let tracked: Vec<(Uuid, String, bool)> = brand
        .into_iter()
        .map(|read| (read.company.id, read.company.name, true))
        .chain(
            competitors
                .into_iter()
                .map(|read| (read.company.id, read.company.name, false)),
        )
        .collect();
    let step = Step::of(days.from, days.to);
    let chart = Chart {
        workspace: txn.scope().workspace().uuid(),
        project,
        filter: &filter,
        days,
    };
    let ids: Vec<Uuid> = tracked.iter().map(|(id, ..)| *id).collect();
    let wanted = match measure {
        Measure::Visibility => Sums::Shares(&ids),
        // The share of voice is a share of the mentions of every company.
        Measure::ShareOfVoice => Sums::AllShares,
        Measure::Position | Measure::Tone => Sums::Counts(&ids),
    };
    let Charted {
        points: mut sums,
        whole,
    } = chart.sums(&txn, wanted).await?;
    let shown = closest(&tracked, measure, &whole);
    let mut changed: BTreeMap<Date, BTreeSet<ChangedSetting>> = BTreeMap::new();
    for (day, kind) in settings_between(&txn, project, days.from, days.to).await? {
        let point = step.begin(day);
        changed.entry(point).or_default().insert(kind.into());
    }
    let points: Vec<(Date, PointSums)> = points(days.from, days.to, step)
        .into_iter()
        .map(|day| (day, sums.remove(&day).unwrap_or_default()))
        .collect();
    Ok(Json(TrendView {
        measure,
        step: match step {
            Step::Day => "day",
            Step::Week => "week",
        },
        points: points
            .iter()
            .map(|(day, point)| TrendPointView {
                day: day.to_string(),
                answers: point.answers,
                kept_pairs: point.kept,
                changed: changed.remove(day).into_iter().flatten().collect(),
            })
            .collect(),
        companies: shown
            .into_iter()
            .map(|(id, name, own)| TrendCompanyView {
                id,
                name,
                own,
                values: points
                    .iter()
                    .map(|(_, point)| measure.at(point, id))
                    .collect(),
            })
            .collect(),
    }))
}

/// The brand, then the competitors whose value over the whole period is closest to its own; one without a value last.
fn closest(
    tracked: &[(Uuid, String, bool)],
    measure: Measure,
    whole: &PointSums,
) -> Vec<(Uuid, String, bool)> {
    let values = tracked.iter().map(|(id, ..)| measure.at(whole, *id));
    let values: Vec<Option<f64>> = values.collect();
    let own = tracked
        .iter()
        .zip(&values)
        .find(|((.., own), _)| *own)
        .and_then(|(_, value)| *value)
        .unwrap_or_default();
    let mut ordered: Vec<(f64, &(Uuid, String, bool))> = tracked
        .iter()
        .zip(values)
        .map(|(one, value)| {
            (
                value.map_or(f64::INFINITY, |value| (value - own).abs()),
                one,
            )
        })
        .collect();
    ordered.sort_by(|(far, one), (other_far, other)| {
        other
            .2
            .cmp(&one.2)
            .then(far.total_cmp(other_far))
            .then_with(|| one.1.cmp(&other.1))
    });
    let shown = ordered.into_iter().take(CLOSEST + 1);
    shown.map(|(_, one)| one.clone()).collect()
}
