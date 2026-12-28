// SPDX-License-Identifier: Apache-2.0
//! Sending rows of the opportunities to other modules: to the action plan and the tracked keywords of research, or to
//! the content plan as headlines with a brief. A target whose module is not there is not offered, and a screen shows
//! no button for it.
//!
//! The rows are found again on the server from the last 28 settled days, so what is sent is what the module counts,
//! never numbers a client wrote.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_content_api::{ContentPlan, HeadlinesAsked, LONGEST_HEADLINE, NewHeadline};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{Observation, Observed, Recommendation, RecordRun, Research, RunId};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use utoipa::ToSchema;
use uuid::Uuid;

use super::opportunities::{Asked, OpportunityView, kind_of, opportunities_of};
use super::search::refused;
use super::{Opened, open};
use crate::domain::opportunities::Kind;

/// The most rows one call sends.
const MOST_ROWS: usize = 50;
/// What a recorded run of these rows is called in research.
const CAPABILITY: &str = "search-opportunities";

const ACTIONS: &str = "actions";
const KEYWORDS: &str = "keywords";
const CONTENT: &str = "content";

const WITHOUT_QUERY: &str = "Only rows with a query can become a tracked keyword or a headline.";
const GONE: &str = "A row is no longer among the opportunities. Load them again.";

/// One row of the opportunities, as the list names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SentRow {
    /// Its kind, such as `losing_clicks`.
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) query: Option<String>,
    #[serde(default)]
    pub(crate) page: Option<String>,
}

/// Rows to send, and where.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SendOpportunitiesInput {
    /// `actions` (the action plan of research), `keywords` (findings research can track) or `content` (headlines of
    /// the content plan, each with a brief).
    pub(crate) to: String,
    /// 1 to 50 rows.
    pub(crate) rows: Vec<SentRow>,
}

/// A row that became a finding of a recorded run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FindingView {
    pub(crate) query: Option<String>,
    pub(crate) page: Option<String>,
    /// Its place in the run, counted from 0: research saves a rank watch from it.
    pub(crate) place: u32,
}

/// A headline the content plan skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkippedView {
    pub(crate) text: String,
    pub(crate) code: String,
    pub(crate) reason: String,
}

/// What became of the rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SendOpportunitiesView {
    pub(crate) to: String,
    /// The run research keeps the rows in, for `actions` and `keywords`.
    pub(crate) run: Option<Uuid>,
    pub(crate) findings: Vec<FindingView>,
    /// Actions or headlines added.
    pub(crate) added: u32,
    /// Headlines the content plan skipped, with the reason a person reads.
    pub(crate) skipped: Vec<SkippedView>,
}

/// Where rows can be sent for this workspace, in a fixed order.
pub(crate) async fn targets(cx: &ModuleContext, scope: &TenantScope) -> Vec<String> {
    let mut found = Vec::new();
    if cx.service::<dyn Research>(scope).await.is_ok() {
        found.extend([ACTIONS.to_owned(), KEYWORDS.to_owned()]);
    }
    if cx.service::<dyn ContentPlan>(scope).await.is_ok() {
        found.push(CONTENT.to_owned());
    }
    found
}

/// A row found again among the opportunities.
struct Found {
    kind: Kind,
    view: OpportunityView,
}

impl Found {
    fn subject(&self) -> &str {
        let query = self.view.query.as_deref();
        query.or(self.view.page.as_deref()).unwrap_or_default()
    }

    /// The numbers of the row, in plain words.
    fn reason(&self) -> String {
        let measures = &self.view.measures;
        let mut parts = vec![format!(
            "{}: {} clicks from {} impressions in the last 28 days",
            self.subject(),
            measures.clicks,
            measures.impressions
        )];
        if let Some(position) = measures.position {
            parts.push(format!("average position {position}"));
        }
        if let Some(before) = self.view.clicks_before {
            parts.push(format!("{before} clicks in the 28 days before"));
        }
        if let Some(gain) = self.view.gain {
            parts.push(format!("about {gain} more clicks to gain"));
        }
        parts.join(", ") + "."
    }

    fn observation(&self) -> Observation {
        let measures = &self.view.measures;
        let details = json!({
            "opportunity": self.kind.name(),
            "clicks": measures.clicks,
            "impressions": measures.impressions,
            "position": measures.position,
            "gain": self.view.gain,
        });
        let details = match details {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        let keyword = self.view.query.is_some();
        Observation {
            kind: if keyword { "keyword" } else { "page" }.to_owned(),
            label: self.subject().to_owned(),
            value: Some(Observed::Number(measures.clicks.into())),
            url: self.view.page.clone(),
            details: Some(details),
        }
    }
}

fn target_asked(to: &str) -> Result<&'static str, Problem> {
    let known = [ACTIONS, KEYWORDS, CONTENT];
    let found = known.into_iter().find(|one| *one == to);
    found.ok_or_else(|| refused("invalid_target", "Choose actions, keywords or content."))
}

/// Finds each asked row among the opportunities of its kind, in the order asked.
async fn found_again(
    cx: &ModuleContext,
    opened: &Opened,
    rows: &[SentRow],
) -> ApiResult<Vec<Found>> {
    let txn = cx.txn(&opened.scope).await?;
    let asked = Asked {
        engine: None,
        only: None,
        limit: u64::MAX,
    };
    let kinds = opportunities_of(cx, &txn, opened, asked).await?.kinds;
    txn.rollback().await?;
    let mut found = Vec::with_capacity(rows.len());
    for row in rows {
        let kind = kind_of(&row.kind)?;
        let of_kind = kinds.iter().find(|one| one.kind == kind.name());
        let same = |view: &&OpportunityView| view.query == row.query && view.page == row.page;
        let view = of_kind.and_then(|one| one.rows.iter().find(same));
        let view = view.ok_or_else(|| refused("row_gone", GONE))?;
        found.push(Found {
            kind,
            view: view.clone(),
        });
    }
    Ok(found)
}

/// Keeps the rows in research as a completed run of Pinler: as actions, each with the advice of its kind, or as
/// findings a person tracks.
async fn to_research(
    cx: &ModuleContext,
    opened: &Opened,
    found: &[Found],
    as_actions: bool,
) -> ApiResult<SendOpportunitiesView> {
    let research = cx.service::<dyn Research>(&opened.scope).await?;
    let run = RunId::new(cx.ids());
    let places = (0..found.len()).map(|place| u32::try_from(place).unwrap_or(u32::MAX));
    let recommendations = found
        .iter()
        .zip(places.clone())
        .map(|(one, place)| Recommendation {
            priority: None,
            title: one.kind.advice().to_owned(),
            reason: one.reason(),
            evidence: vec![u64::from(place)],
        });
    let recommendations: Vec<Recommendation> = if as_actions {
        recommendations.collect()
    } else {
        Vec::new()
    };
    let added = u32::try_from(recommendations.len()).unwrap_or(u32::MAX);
    let mut input = Map::new();
    input.insert("project".to_owned(), json!(opened.id()));
    let record = RecordRun {
        id: run,
        project: ProjectId::from(opened.id()),
        capability: CAPABILITY.to_owned(),
        series_key: format!("site-data:{}", opened.id()),
        input,
        observations: found.iter().map(Found::observation).collect(),
        recommendations,
        at: cx.now(),
        trigger: None,
    };
    let txn = cx.txn(&opened.scope).await?;
    research.record(&opened.call, &txn, record).await??;
    txn.commit().await?;
    let findings = found.iter().zip(places).map(|(one, place)| FindingView {
        query: one.view.query.clone(),
        page: one.view.page.clone(),
        place,
    });
    Ok(SendOpportunitiesView {
        to: if as_actions { ACTIONS } else { KEYWORDS }.to_owned(),
        run: Some(run.uuid()),
        findings: findings.collect(),
        added,
        skipped: Vec::new(),
    })
}

/// Adds the rows to the content plan as headlines, each with a brief of its advice and numbers.
async fn to_content(
    cx: &ModuleContext,
    opened: &Opened,
    found: &[Found],
) -> ApiResult<SendOpportunitiesView> {
    let content = cx.service::<dyn ContentPlan>(&opened.scope).await?;
    let headlines = found.iter().map(|one| {
        let query = one.view.query.clone().unwrap_or_default();
        let headline: String = query.chars().take(LONGEST_HEADLINE).collect();
        NewHeadline {
            headline,
            brief: Some(format!("{} {}", one.kind.advice(), one.reason())),
            query: Some(query),
        }
    });
    let asked = HeadlinesAsked {
        project: ProjectId::from(opened.id()),
        headlines: headlines.collect(),
    };
    let txn = cx.txn(&opened.scope).await?;
    let done = content.add_headlines(&opened.call, &txn, asked).await??;
    txn.commit().await?;
    let skipped = done.skipped.into_iter().map(|one| SkippedView {
        text: one.text,
        code: one.code,
        reason: one.reason,
    });
    Ok(SendOpportunitiesView {
        to: CONTENT.to_owned(),
        run: None,
        findings: Vec::new(),
        added: u32::try_from(done.added.len()).unwrap_or(u32::MAX),
        skipped: skipped.collect(),
    })
}

/// Send rows of the opportunities
///
/// Sends up to 50 rows to the action plan of research (each an open action with the advice of its kind and the row's
/// numbers as its reason), to research as findings a person can track (rows with a query), or to the content plan as
/// headlines with a brief (rows with a query). The rows are found again from the last 28 settled days. A target whose
/// module is not there answers as that module's absence does.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/search/opportunities/send",
    operation_id = "sendSearchOpportunities",
    params(("projectId" = Uuid, Path, description = "The project.")),
    request_body = SendOpportunitiesInput,
    responses(
        (status = 200, description = "What became of the rows.", body = SendOpportunitiesView),
        (status = 422, description = "No row, too many rows, an unknown target or kind, a row without a query for keywords or content, or a row no longer among the opportunities.")
    )
)]
pub(crate) async fn send_search_opportunities(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Json(input): Json<SendOpportunitiesInput>,
) -> ApiResult<Json<SendOpportunitiesView>> {
    let to = target_asked(&input.to)?;
    if !(1..=MOST_ROWS).contains(&input.rows.len()) {
        return Err(refused("invalid_rows", "Send 1 to 50 rows.").into());
    }
    let needs_query = to != ACTIONS;
    if needs_query && input.rows.iter().any(|row| row.query.is_none()) {
        return Err(refused("row_without_query", WITHOUT_QUERY).into());
    }
    let opened = open(&cx, &caller, project).await?;
    let found = found_again(&cx, &opened, &input.rows).await?;
    let sent = match to {
        CONTENT => to_content(&cx, &opened, &found).await?,
        _ => to_research(&cx, &opened, &found, to == ACTIONS).await?,
    };
    Ok(Json(sent))
}

pub(crate) fn send_opportunities_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("send_search_opportunities"))
        .description("Send up to 50 rows of a project's search opportunities to the action plan, to research as keywords to track, or to the content plan as headlines with a brief.")
        .hints(ToolHints::writes())
}
