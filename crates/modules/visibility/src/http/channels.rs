// SPDX-License-Identifier: Apache-2.0
//! Which kinds of sources stand behind answers that name each company, and the way from an engine to the pages of a
//! domain.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::sources::{DomainOwnerView, Owners, share};
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::flow::{Step, sections};
use crate::store::channels::{citations_by_named, steps_to};
use crate::store::engines::engines_of;

/// A row with fewer citations says little.
const FEW: i64 = 20;
/// The pages a flow is made of, by engine.
const MOST_STEPS: u64 = 5000;
/// The competitors with a column.
const MOST_COMPETITORS: usize = 9;

/// A kind of source beside the companies the answers name.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChannelView {
    /// The kind, as the sources name it; empty for all sources.
    pub(crate) kind: Option<String>,
    pub(crate) citations: i64,
    /// Its share of all citations, from 0 to 1.
    pub(crate) share: f64,
    /// Fewer than 20 citations, too few to compare.
    pub(crate) few: bool,
    /// For each company of the list: the share of these citations that stand in answers which name it, from 0 to 1.
    pub(crate) named: Vec<f64>,
}

/// The kinds of sources beside the companies.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChannelsView {
    /// The brand first, then the nine competitors that stand beside most citations.
    pub(crate) companies: Vec<DomainOwnerView>,
    /// How many competitors the project tracks.
    pub(crate) all_competitors: usize,
    pub(crate) all: ChannelView,
    /// The most cited kind first.
    pub(crate) kinds: Vec<ChannelView>,
}

pub(crate) fn channels_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_channels"))
        .description("Read which kinds of sources stand behind the answers that name each tracked company: for each kind its citations and, per company, the share of them in answers that name it, beside all sources. Holds the brand and the nine competitors beside most citations. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The citations of a row: all of them, and those in answers that name each company.
#[derive(Default)]
struct Row {
    all: i64,
    named: BTreeMap<Uuid, i64>,
}

impl Row {
    fn add(&mut self, company: Option<Uuid>, citations: i64) {
        match company {
            Some(company) => *self.named.entry(company).or_default() += citations,
            None => self.all += citations,
        }
    }

    fn view(&self, kind: Option<&str>, whole: i64, companies: &[DomainOwnerView]) -> ChannelView {
        let of = |one: &DomainOwnerView| {
            let named = self.named.get(&one.id).copied().unwrap_or_default();
            share(named, self.all).unwrap_or(0.0)
        };
        ChannelView {
            kind: kind.map(str::to_owned),
            citations: self.all,
            share: share(self.all, whole).unwrap_or(0.0),
            few: self.all < FEW,
            named: companies.iter().map(of).collect(),
        }
    }
}

/// Read which kinds of sources stand behind answers that name each company
///
/// Counted from the answers still kept.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/sources/channels",
    operation_id = "getVisibilityChannels",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The kinds of sources beside the companies.", body = ChannelsView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_channels(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<ChannelsView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let marked = Owners::read(&txn, project).await?;
    let mut all = Row::default();
    let mut kinds: BTreeMap<&str, Row> = BTreeMap::new();
    let cited = citations_by_named(&txn, project, &filter, days).await?;
    for one in &cited {
        all.add(one.company_id, one.citations);
        let (kind, _) = marked.kind(&one.domain);
        kinds
            .entry(kind)
            .or_default()
            .add(one.company_id, one.citations);
    }
    let (mut companies, mut rivals): (Vec<_>, Vec<_>) =
        marked.companies().iter().cloned().partition(|one| one.own);
    let all_competitors = rivals.len();
    rivals.sort_by_key(|one| std::cmp::Reverse(all.named.get(&one.id).copied()));
    companies.extend(rivals.into_iter().take(MOST_COMPETITORS));
    let mut views: Vec<ChannelView> = kinds
        .iter()
        .map(|(kind, row)| row.view(Some(kind), all.all, &companies))
        .collect();
    views.sort_by_key(|row| std::cmp::Reverse(row.citations));
    Ok(Json(ChannelsView {
        all: all.view(None, all.all, &companies),
        kinds: views,
        companies,
        all_competitors,
    }))
}

/// An engine that cites the domain.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlowEngineView {
    pub(crate) plugin: String,
    pub(crate) route: String,
    pub(crate) citations: i64,
}

/// A part of the site the engines read.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlowSectionView {
    /// The first step of the path, as in `/blog`; `/` for the front page and the pages right below it.
    pub(crate) section: String,
    pub(crate) citations: i64,
    /// The citations of each engine of the list.
    pub(crate) by_engine: Vec<i64>,
    /// How many of its pages are cited, and the three most cited ones.
    pub(crate) all_pages: usize,
    pub(crate) pages: Vec<FlowPageView>,
}

/// A page the engines read.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlowPageView {
    pub(crate) url: String,
    pub(crate) title: Option<String>,
    pub(crate) citations: i64,
}

/// The way from the engines to the pages of a domain.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlowView {
    pub(crate) citations: i64,
    /// The engine that cites the domain most first.
    pub(crate) engines: Vec<FlowEngineView>,
    /// The most cited part of the site first.
    pub(crate) sections: Vec<FlowSectionView>,
    /// More pages are cited than the 5,000 most cited ones, counted for each engine, that all of this is made of.
    pub(crate) most_cited_only: bool,
}

pub(crate) fn flow_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_source_flow"))
        .description("Read how the engines reach one cited domain in a period: which part of the site each engine cites, how often, and the most cited pages of each part. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Read the way from the engines to the pages of a domain
///
/// Counted from the answers still kept.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/sources/{domain}/flow",
    operation_id = "getVisibilitySourceFlow",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("domain" = String, Path, description = "The domain, as the sources name it."),
        FiguresQuery
    ),
    responses(
        (status = 200, description = "The engines, the parts of the site and their pages.", body = FlowView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_source_flow(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, domain)): Path<(Uuid, String)>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<FlowView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let mut steps = steps_to(&txn, project, &filter, days, &domain, MOST_STEPS + 1).await?;
    let most = usize::try_from(MOST_STEPS).unwrap_or(usize::MAX);
    let most_cited_only = steps.len() > most;
    steps.truncate(most);
    let mut by_engine: BTreeMap<Uuid, i64> = BTreeMap::new();
    for step in &steps {
        *by_engine.entry(step.engine_id).or_default() += step.citations;
    }
    let known = engines_of(&txn, project).await?;
    let mut engines: Vec<(Uuid, FlowEngineView)> = known
        .into_iter()
        .filter_map(|engine| {
            let view = FlowEngineView {
                citations: *by_engine.get(&engine.id)?,
                plugin: engine.plugin_id,
                route: engine.engine_key,
            };
            Some((engine.id, view))
        })
        .collect();
    engines.sort_by_key(|(_, engine)| std::cmp::Reverse(engine.citations));
    let rows = sections(
        steps
            .into_iter()
            .map(|step| Step {
                engine: step.engine_id,
                key: step.page_key,
                url: step.url,
                title: step.title,
                citations: step.citations,
            })
            .collect(),
    );
    let of_engines = |row: &BTreeMap<Uuid, i64>| {
        let of = |(id, _): &(Uuid, FlowEngineView)| row.get(id).copied().unwrap_or_default();
        engines.iter().map(of).collect()
    };
    let sections = rows.into_iter().map(|row| FlowSectionView {
        by_engine: of_engines(&row.by_engine),
        section: row.name,
        citations: row.citations,
        all_pages: row.all_pages,
        pages: row
            .pages
            .into_iter()
            .map(|page| FlowPageView {
                url: page.url,
                title: page.title,
                citations: page.citations,
            })
            .collect(),
    });
    let sections = sections.collect();
    Ok(Json(FlowView {
        citations: by_engine.values().sum(),
        engines: engines.into_iter().map(|(_, engine)| engine).collect(),
        sections,
        most_cited_only,
    }))
}
