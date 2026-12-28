// SPDX-License-Identifier: Apache-2.0
//! Companies that answers name and the project does not track. Adding one is the ordinary save of a competitor.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::sources::Owners;
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::found_names::{Finder, Named, Sites, Told, Tracked};
use crate::domain::setup::website;
use crate::domain::source_kinds::{OTHER, SHOP};
use crate::store::browse::latest_words;
use crate::store::companies::companies_of;
use crate::store::extras::blocks;
use crate::store::figures::{Days, Filter};
use crate::store::sources::domains_cited;
use crate::tables::kinds::{CompanyKind, ExtraKind};

/// The companies in the list, and the answers they are looked for in, a portion at a time.
const MOST: usize = 50;
const READ: usize = 2_000;
const PORTION: usize = 100;
/// The product cards whose sites count.
const CARDS: u64 = 2_000;

/// A company that answers name and the project does not track.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FoundCompanyView {
    /// As the latest answer writes it.
    pub(crate) name: String,
    /// The site called the same, which the answers cite or a product card leads to.
    pub(crate) site: String,
    pub(crate) answers: usize,
    pub(crate) prompts: usize,
    /// The latest answer that names it.
    pub(crate) answer_id: Uuid,
}

/// The companies nobody tracks in the answers of a filter.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FoundCompaniesView {
    /// The ones in most answers first, at most 50.
    pub(crate) companies: Vec<FoundCompanyView>,
    /// The answers they were looked for in: the latest of the period, at most 2,000.
    pub(crate) read: usize,
}

pub(crate) fn found_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("find_visibility_competitors"))
        .description("Find companies that the answers of a project name in at least two answers and that the project does not track, each with its site, how many answers and prompts name it, and the latest of those answers. Takes the filters of the overview. Check the site before you track one with save_visibility_company.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Find companies that answers name and the project does not track
///
/// A name counts when a site is called the same, one the answers cite or one a product card leads to. No model is asked.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/companies/found",
    operation_id = "listVisibilityFoundCompanies",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The companies.", body = FoundCompaniesView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn list_visibility_found_companies(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<FoundCompaniesView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let (read, found) = found_companies(&txn, project, &filter, days).await?;
    let companies = found.into_iter().take(MOST).map(|one| FoundCompanyView {
        name: one.name,
        site: one.site,
        answers: one.answers,
        prompts: one.prompts,
        answer_id: one.answer,
    });
    Ok(Json(FoundCompaniesView {
        companies: companies.collect(),
        read,
    }))
}

/// How many answers were read, and the companies nobody tracks that at least two of them name.
pub(crate) async fn found_companies(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<(usize, Vec<Named>), DbErr> {
    let sites = company_sites(txn, project, filter, days).await?;
    let mut finder = Finder::default();
    let mut read = 0;
    let mut after = None;
    while read < READ {
        let portion = u64::try_from(PORTION).unwrap_or(u64::MAX);
        let answers = latest_words(txn, project, (filter, days), after, portion).await?;
        read += answers.len();
        after = answers.last().map(|one| (one.received_at, one.id));
        let is_last = answers.len() < PORTION;
        for one in answers {
            let told = Told {
                answer: one.id,
                prompt: one.prompt_id,
                text: one.text,
            };
            finder.read(&told, &sites);
        }
        if is_last {
            break;
        }
    }
    let tracked = tracked_names(txn, project).await?;
    Ok((read, finder.untracked(&tracked)))
}

/// The names of every tracked company.
pub(crate) async fn tracked_names(txn: &TenantTxn, project: Uuid) -> Result<Tracked, DbErr> {
    let mut tracked = companies_of(txn, project, CompanyKind::Brand).await?;
    tracked.extend(companies_of(txn, project, CompanyKind::Competitor).await?);
    let names = tracked.into_iter().flat_map(|one| {
        let own = std::iter::once(one.company.name);
        own.chain(one.names)
    });
    Ok(Tracked::of(names))
}

/// The sites of these days that may belong to a company nobody tracks: the cited ones and those of the product cards,
/// without the ones that are known to be something else, such as a directory or a tracked company's.
pub(crate) async fn company_sites(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<Sites, DbErr> {
    let owners = Owners::read(txn, project).await?;
    let cited = domains_cited(txn, project, filter, days).await?;
    let cards = blocks(txn, project, filter, days, ExtraKind::Product, CARDS).await?;
    let of_cards = cards.into_iter().filter_map(|card| {
        let site = website(&card.url?).ok()?;
        Some(site.host)
    });
    let hosts: BTreeSet<String> = cited
        .into_iter()
        .map(|one| one.domain)
        .chain(of_cards)
        .collect();
    let may_be = |domain: &str| [OTHER, SHOP].contains(&owners.kind(domain).0);
    Ok(Sites::of(hosts.iter().map(String::as_str), may_be))
}
