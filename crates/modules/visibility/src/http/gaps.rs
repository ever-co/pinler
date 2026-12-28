// SPDX-License-Identifier: Apache-2.0
//! The content gaps of a project: the prompts whose answers cite pages of its competitors and never one of its own.

use std::cmp::Reverse;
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
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::sources::Owners;
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::gaps::{Cited, ENOUGH, Gap, Owner, gaps};
use crate::store::figures::{Days, Filter};
use crate::store::gaps::{answers_citing_by_prompt, domains_by_prompt};
use crate::store::prompts::prompts_of;

/// The gaps of a page, and the most of them.
const PAGE: usize = 25;
const MOST: usize = 100;
/// The domains a gap names.
const DOMAINS: usize = 3;

/// Which gaps of the list.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct GapsQuery {
    /// The `next` of the page before.
    #[serde(default)]
    pub(crate) cursor: Option<String>,
    /// From 1 to 100; 25 when empty.
    #[serde(default)]
    pub(crate) limit: Option<usize>,
}

/// A competitor the answers of a prompt cite.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GapCompanyView {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    pub(crate) citations: i64,
}

/// A prompt whose answers cite competitors and never the brand.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GapView {
    pub(crate) prompt_id: Uuid,
    pub(crate) prompt: String,
    /// The pages of competitors in its answers, each once an answer; its variants and translations count with it.
    pub(crate) citations: i64,
    /// The most cited first.
    pub(crate) companies: Vec<GapCompanyView>,
    /// Up to three of their domains, the most cited first.
    pub(crate) domains: Vec<String>,
}

/// The gaps of a filter.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GapsView {
    /// How many there are in all.
    pub(crate) all: usize,
    /// The one with the most citations of competitors first; of two alike, the older prompt.
    pub(crate) gaps: Vec<GapView>,
    /// Asks for the rest; empty at the end.
    pub(crate) next: Option<String>,
    /// Whether any tracked competitor has a domain. Without one there is nothing to compare with.
    pub(crate) competitors_have_domains: bool,
}

pub(crate) fn gaps_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_gaps"))
        .description("List the content gaps of a project in a period: the prompts whose answers cite pages of tracked competitors in at least two answers and no page of the brand in any, with the competitors and domains cited instead. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The prompts that are a gap now.
pub(crate) async fn open_gaps(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<BTreeSet<Uuid>, DbErr> {
    let marked = Owners::read(txn, project).await?;
    let open = found(txn, project, filter, days, &marked).await?;
    Ok(open.into_iter().map(|(prompt, _, _)| prompt).collect())
}

/// Where a gap stands in the list: the most cited first, and the older prompt of two alike.
type Place = (Reverse<i64>, Uuid);

/// A place as a cursor: the citations of its gap, and its prompt. It stays good when that gap closes.
fn cursor_of(gap: &GapView) -> String {
    format!("{}.{}", gap.citations, gap.prompt_id)
}

fn place_of((prompt, _, gap): &(Uuid, String, Gap)) -> Place {
    (Reverse(gap.citations), *prompt)
}

fn place_at(cursor: &str) -> Option<Place> {
    let (citations, prompt) = cursor.split_once('.')?;
    Some((Reverse(citations.parse().ok()?), prompt.parse().ok()?))
}

/// The gaps of a filter, each with its prompt, in the order of the list.
async fn found(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    marked: &Owners,
) -> Result<Vec<(Uuid, String, Gap)>, DbErr> {
    let prompts = prompts_of(txn, project).await?;
    let parents: BTreeMap<Uuid, Uuid> = prompts
        .iter()
        .map(|one| (one.id, one.parent_id.unwrap_or(one.id)))
        .collect();
    let owner = |domain: &str| {
        marked.of(domain).map(|one| {
            if one.own {
                Owner::Brand
            } else {
                Owner::Competitor(one.id)
            }
        })
    };
    let mut whole: BTreeMap<(Uuid, String), Cited> = BTreeMap::new();
    for one in domains_by_prompt(txn, project, filter, days).await? {
        let prompt = parents
            .get(&one.prompt_id)
            .copied()
            .unwrap_or(one.prompt_id);
        let row = whole
            .entry((prompt, one.domain.clone()))
            .or_insert_with(|| Cited {
                prompt,
                domain: one.domain,
                citations: 0,
                answers: 0,
            });
        row.citations += one.citations;
        row.answers += one.answers;
    }
    let cited: Vec<Cited> = whole.into_values().collect();
    let mut open = gaps(&cited, owner);
    let unsure = |gap: &Gap| !gap.certain;
    let asked: Vec<Uuid> = parents
        .iter()
        .filter(|(_, whole)| open.get(whole).is_some_and(unsure))
        .map(|(prompt, _)| *prompt)
        .collect();
    let theirs: BTreeSet<&String> = open
        .values()
        .filter(|gap| unsure(gap))
        .flat_map(|gap| gap.domains.iter().map(|(domain, _)| domain))
        .collect();
    let theirs: Vec<String> = theirs.into_iter().cloned().collect();
    let mut answers: BTreeMap<Uuid, i64> = BTreeMap::new();
    for (prompt, count) in
        answers_citing_by_prompt(txn, project, filter, days, &asked, &theirs).await?
    {
        let whole = parents.get(&prompt).copied().unwrap_or(prompt);
        *answers.entry(whole).or_default() += count;
    }
    open.retain(|prompt, gap| {
        gap.certain || answers.get(prompt).is_some_and(|count| *count >= ENOUGH)
    });
    let texts: BTreeMap<Uuid, String> = prompts.into_iter().map(|one| (one.id, one.text)).collect();
    let mut open: Vec<_> = open
        .into_iter()
        .filter_map(|(prompt, gap)| Some((prompt, texts.get(&prompt)?.clone(), gap)))
        .collect();
    open.sort_by_key(place_of);
    Ok(open)
}

fn gap_view(prompt: Uuid, text: String, gap: Gap, marked: &Owners) -> GapView {
    let mut companies: Vec<GapCompanyView> = gap
        .competitors
        .into_iter()
        .filter_map(|(id, citations)| {
            Some(GapCompanyView {
                id,
                name: marked.company(id)?.name.clone(),
                citations,
            })
        })
        .collect();
    companies.sort_by(|one, other| {
        let most = other.citations.cmp(&one.citations);
        most.then_with(|| one.name.cmp(&other.name))
    });
    let domains = gap.domains.into_iter().take(DOMAINS);
    GapView {
        prompt_id: prompt,
        prompt: text,
        citations: gap.citations,
        companies,
        domains: domains.map(|(domain, _)| domain).collect(),
    }
}

/// List the prompts that lead to competitors and never to the brand
///
/// A prompt is a gap when at least two of its answers cite a page of a tracked competitor and none cites one of the
/// brand. Whose a page is follows the domains of the companies.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/gaps",
    operation_id = "listVisibilityGaps",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery, GapsQuery),
    responses(
        (status = 200, description = "The gaps.", body = GapsView),
        (status = 422, description = "The days, an id, the cursor or the limit do not read.")
    )
)]
pub(crate) async fn list_visibility_gaps(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
    Query(GapsQuery { cursor, limit }): Query<GapsQuery>,
) -> ApiResult<Json<GapsView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let limit = limit.unwrap_or(PAGE);
    if !(1..=MOST).contains(&limit) {
        return Err(Problem::new(422, "invalid_limit", "Ask for 1 to 100 gaps at once.").into());
    }
    let after = cursor.filter(|cursor| !cursor.is_empty()).map(|cursor| {
        place_at(&cursor).ok_or_else(|| {
            Problem::new(
                422,
                "invalid_cursor",
                "This is no place in the list of gaps.",
            )
        })
    });
    let after = after.transpose()?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let marked = Owners::read(&txn, project).await?;
    let open = found(&txn, project, &filter, days, &marked).await?;
    let all = open.len();
    let start = after.map_or(0, |last| open.partition_point(|one| place_of(one) <= last));
    let page: Vec<GapView> = open
        .into_iter()
        .skip(start)
        .take(limit)
        .map(|(prompt, text, gap)| gap_view(prompt, text, gap, &marked))
        .collect();
    let next = page.last().filter(|_| start + page.len() < all);
    Ok(Json(GapsView {
        all,
        next: next.map(cursor_of),
        gaps: page,
        competitors_have_domains: marked.rivals_have_domains(),
    }))
}
