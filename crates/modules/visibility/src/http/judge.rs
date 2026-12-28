// SPDX-License-Identifier: Apache-2.0
//! The judge of a project and its report: who rules on the answers now, the model of its set-up or names alone, and how
//! that judge did on the held-out part of the labelled set against the targets of the plan.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_judge_model::score::{Bound, Report, Tally};
use ever_pinler_judge_model::{NAMES_VERSION, Pinned, version_of};
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, open};
use crate::judge_reports::report_of;
use crate::store::companies::{brand_row, chosen_judge};
use crate::tables::kinds::JudgeMode;

/// One figure of a report against its target.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FigureView {
    /// `stateAccuracy`, `mentionsFound`, `falseMentions`, `recommendedF1`, `toneExact`, `oppositeTones`,
    /// `passageHolds` or `worstLanguage`.
    pub(crate) name: String,
    /// What it counts: the right rulings, or for a figure held to a ceiling the wrong ones.
    pub(crate) count: u32,
    /// The labels it counts among.
    pub(crate) total: u32,
    /// The share, from 0 to 1.
    pub(crate) value: f64,
    pub(crate) target: f64,
    /// `atLeast` or `atMost`: how the share is held to the target.
    pub(crate) bound: String,
    pub(crate) met: bool,
}

/// The right states among the labels of one kind or language.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TallyView {
    /// The state of the label (`named`, `other_meaning`, `other_company`, `knows_nothing`, `not_named`), or the
    /// language.
    pub(crate) key: String,
    pub(crate) right: u32,
    pub(crate) total: u32,
}

/// How a judge version did on the held-out part of the labelled set.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReportView {
    pub(crate) set_version: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) measured_at: OffsetDateTime,
    /// The held-out answers read, and their labels.
    pub(crate) answers: u32,
    pub(crate) labels: u32,
    /// Whether every figure meets its target. A model judge that does not, does not ship.
    pub(crate) met: bool,
    pub(crate) figures: Vec<FigureView>,
    /// The right states by the state of the label.
    pub(crate) states: Vec<TallyView>,
    /// The right states by language.
    pub(crate) languages: Vec<TallyView>,
}

/// Who rules on the answers of a project, and how well.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JudgeReportView {
    /// `model` when the model chosen with the brand rules on each company of an answer, `names` when names alone do.
    pub(crate) judged_by: String,
    /// Why names alone rule, when they do: `chosen` (the brand is judged by names), `no_model` (nobody chose a model)
    /// or `not_connected` (the workspace has not connected the chosen model).
    pub(crate) names_because: Option<String>,
    /// The exact model that was chosen, when it is not the plugin's own choice.
    pub(crate) model: Option<String>,
    /// The version of the judge that rules now.
    pub(crate) version: String,
    /// Its report on the labelled set, when it was measured.
    pub(crate) report: Option<ReportView>,
}

/// The judge that rules on the answers of a project now, and why names alone rule when they do.
struct Ruler {
    by_model: bool,
    names_because: Option<&'static str>,
    model: Option<String>,
    version: String,
}

impl Ruler {
    fn names(because: &'static str, model: Option<String>) -> Self {
        Self {
            by_model: false,
            names_because: Some(because),
            model,
            version: NAMES_VERSION.to_owned(),
        }
    }
}

async fn ruler_of(cx: &ModuleContext, scope: &TenantScope, opened: &Opened) -> ApiResult<Ruler> {
    let brand = brand_row(&opened.txn, opened.project).await?;
    let chosen = brand.as_ref().and_then(chosen_judge);
    let Some(brand) = brand.filter(|brand| brand.judge_mode == JudgeMode::Model) else {
        return Ok(Ruler::names("chosen", chosen.and_then(|(_, model)| model)));
    };
    let Some((part, model)) = chosen else {
        return Ok(Ruler::names("no_model", None));
    };
    let connected = cx
        .connected_as::<dyn ModelChat>(scope, &part, brand.judge_connection_id)
        .await
        .is_ok();
    if !connected {
        return Ok(Ruler::names("not_connected", model));
    }
    let pinned = Pinned {
        part: part.to_string(),
        model: model.clone(),
    };
    Ok(Ruler {
        by_model: true,
        names_because: None,
        model,
        version: version_of(&pinned),
    })
}

fn whole(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn tallies(counts: Vec<(String, Tally)>) -> Vec<TallyView> {
    counts
        .into_iter()
        .map(|(key, tally)| TallyView {
            key,
            right: whole(tally.right),
            total: whole(tally.total),
        })
        .collect()
}

fn report_view(report: Report, measured_at: OffsetDateTime) -> ReportView {
    let figures = report
        .figures
        .into_iter()
        .map(|figure| FigureView {
            name: figure.name,
            count: whole(figure.count),
            total: whole(figure.total),
            value: figure.value,
            target: figure.target,
            bound: match figure.bound {
                Bound::AtLeast => "atLeast",
                Bound::AtMost => "atMost",
            }
            .to_owned(),
            met: figure.met,
        })
        .collect();
    ReportView {
        set_version: report.set_version,
        measured_at,
        answers: whole(report.answers),
        labels: whole(report.labels),
        met: report.met,
        figures,
        states: tallies(report.states.into_iter().collect()),
        languages: tallies(report.languages.into_iter().collect()),
    }
}

pub(crate) fn get_judge_report_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_judge_report"))
        .description("Read who rules on the answers of a project, the model chosen with its brand or the names alone and why, and how that judge did on the held-out part of the labelled set: state accuracy, real and false mentions, recommendations, tone, passages and the weakest language, each against its target, with the right states by label and by language and the day it was measured.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The judge of a project and its report on the labelled set.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/judge-report",
    operation_id = "getJudgeReport",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The judge and its report.", body = JudgeReportView))
)]
pub(crate) async fn get_judge_report(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<JudgeReportView>> {
    let opened = open(&cx, &caller, id).await?;
    let scope = TenantScope::of(&caller);
    let ruler = ruler_of(&cx, &scope, &opened).await?;
    opened.txn.commit().await?;
    let report = report_of(&cx, &ruler.version).await?;
    Ok(Json(JudgeReportView {
        judged_by: if ruler.by_model { "model" } else { "names" }.to_owned(),
        names_because: ruler.names_because.map(str::to_owned),
        model: ruler.model,
        version: ruler.version,
        report: report.map(|(report, measured_at)| report_view(report, measured_at)),
    }))
}
