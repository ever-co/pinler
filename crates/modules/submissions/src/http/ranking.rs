// SPDX-License-Identifier: Apache-2.0
//! The ranking of destinations for a project, the destinations to try in place of an entry that was removed or
//! declined, and the sites and lists the catalog does not cover yet.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destination_api::Playbook;
use ever_pinler_destinations::{Eligibility, FactSource, UnknownRule, UnmetRule};
use ever_pinler_http::{ApiResult, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_research_data_api::{ResearchData, SiteReadingsAsked};
use ever_pinler_submissions_api::{ProductProfile, no_profile};
use sea_orm::{
    ColumnTrait as _, DbErr, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{Object, ObjectBuilder, Type};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::destinations::PAGES;
use super::summary::SiteReadingView;
use super::{Opened, entries, open};
use crate::catalogue::destinations;
use crate::discovery::list_readings;
use crate::profiles;
use crate::ranking::{
    Blocker, Candidate, LinkedList, NOT_REPLACEABLE, NoReplacements, OpenEntry, Product, Ranked,
    Standing, Taken, UNKNOWN_GOAL, candidates, linked_lists, owned_hosts, rank, replacements,
    sites_to_measure,
};
use crate::summary::{CLOSED, Figures};
use crate::tables::entry;
use crate::tables::kinds::{Goal, State as EntryState};
use crate::views::{DestinationSummaryView, words};

pub(crate) fn recommend_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("recommend_destinations"))
        .description("Rank destinations for the product profile. Each one comes with the reasons for its score, unmet requirements and listings it needs first. A destination whose own site the project's AI answers cited in the last 90 days ranks higher and says how often. siteMetrics gives the site's referring domains and monthly visits from the project's newest backlinks and domain runs, with the day each was read; to measure a site, call estimate_research, show the cost to the person, then run_research with its site as target.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .differs("goal", "The default of fit stands in the schema now; without goal the ranking is by fit as before.")
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(crate) fn replacements_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_submission_replacements"))
        .description("For an entry the destination removed or declined, suggest up to three destinations to try instead, from the same ranking as recommend_destinations. Destinations of the same kind come first; any destination the project already has an entry for, does not qualify for or needs another listing for first is left out. Prepare one with prepare_submission.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn candidates_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_destination_candidates"))
        .description("List sites the project's AI answers cited in the last 90 days that the destination catalog has no playbook for, with how many times. Sites with a playbook, GitHub and the product's own sites are left out. Review a site before proposing it for the catalog.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(crate) fn lists_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_linked_lists"))
        .description("List GitHub lists that the curated lists this project prepared entries for link to, with the lists that link to each one, most linked first. Lists with a playbook and the product's own repository are left out. Each comes from Pinler's newest reading of a list it prepared an entry for. Review a list before proposing it for the catalog.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

/// What each goal orders by, as the old API said it.
const GOALS_SAID: &str = "fit (default) orders by score. authority orders measured sites by referring domains and reach by visits a month, with unmeasured destinations after them in fit order.";

/// A goal asked for: one of the three, fit when none is given, or the old sentence.
fn goal_asked() -> Object {
    let word = ObjectBuilder::new().schema_type(Type::String);
    let word = word
        .enum_values(Some(Goal::WORDS))
        .default(Some(json!("fit")))
        .description(Some(GOALS_SAID));
    let said = Extensions::from_iter([("x-message", json!(UNKNOWN_GOAL))]);
    word.extensions(Some(said)).build()
}

fn reached_states() -> Object {
    words(&["sent", "accepted", "listed"])
}

/// What the ranking orders by.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct GoalAsked {
    /// One of fit, authority and reach; the schema says what each orders by.
    #[param(schema_with = goal_asked)]
    pub(crate) goal: Option<String>,
}

/// A rule of a destination the product does not meet.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = EligibilityUnmet)]
pub(crate) struct UnmetView {
    fact: String,
    reason: String,
    /// What is known of the product for that fact.
    actual: Value,
    /// The day the product meets the rule by waiting alone, when it does.
    #[schema(format = Date)]
    qualifies_on: Option<String>,
}

/// A rule of a destination that nothing known of the product answers.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = EligibilityUnknown)]
pub(crate) struct UnknownView {
    fact: String,
    reason: String,
}

/// Whether the product meets the rules a destination publishes.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Eligibility)]
pub(crate) struct EligibilityView {
    eligible: bool,
    unmet: Vec<UnmetView>,
    unknown: Vec<UnknownView>,
}

impl EligibilityView {
    fn of(eligibility: Eligibility) -> Self {
        let unmet = eligibility
            .unmet
            .into_iter()
            .map(|rule: UnmetRule| UnmetView {
                fact: rule.fact,
                reason: rule.reason,
                actual: rule.actual,
                qualifies_on: rule.qualifies_on,
            });
        let unknown = eligibility
            .unknown
            .into_iter()
            .map(|rule: UnknownRule| UnknownView {
                fact: rule.fact,
                reason: rule.reason,
            });
        Self {
            eligible: eligibility.eligible,
            unmet: unmet.collect(),
            unknown: unknown.collect(),
        }
    }
}

/// A listing a destination needs first.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationBlocker)]
pub(crate) struct BlockerView {
    destination_id: String,
    name: String,
    #[schema(schema_with = reached_states)]
    state: String,
}

impl BlockerView {
    fn of(blocker: Blocker) -> Self {
        Self {
            destination_id: blocker.destination_id,
            name: blocker.name,
            state: blocker.state,
        }
    }
}

/// The project's entry for a destination that is not closed.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = RecommendedEntry)]
pub(crate) struct OpenEntryView {
    #[schema(format = Uuid)]
    id: String,
    #[schema(schema_with = crate::entry_views::states)]
    state: String,
}

impl OpenEntryView {
    /// The view of an entry by its id and state.
    pub(crate) fn new(id: Uuid, state: EntryState) -> Self {
        Self {
            id: id.to_string(),
            state: state.word(),
        }
    }
}

/// The authority and reach of a destination's own site.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationSiteMetrics)]
pub(crate) struct SiteMetricsView {
    /// Host to measure, without www. Use it as the target of a backlinks or domain run.
    site: String,
    /// Referring domains from the newest backlinks run on the site.
    #[schema(required = true)]
    referring_domains: Option<SiteReadingView>,
    /// Estimated organic visits a month from the newest domain run on the site.
    #[schema(required = true)]
    monthly_visits: Option<SiteReadingView>,
}

/// A destination with its score, the reasons for it and where the project stands with it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationRecommendation)]
pub(crate) struct RecommendationView {
    destination: DestinationSummaryView,
    score: i64,
    reasons: Vec<String>,
    eligibility: EligibilityView,
    blocked_by: Vec<BlockerView>,
    #[schema(required = true)]
    submission: Option<OpenEntryView>,
    /// Authority and reach of the destination's own site, from the project's newest completed backlinks and domain
    /// runs on that host. Null for a list hosted on GitHub. The readings do not change the score.
    #[schema(required = true)]
    site_metrics: Option<SiteMetricsView>,
}

impl RecommendationView {
    pub(crate) fn of(ranked: Ranked<'_>, now: OffsetDateTime) -> Self {
        let submission = ranked.submission.map(|entry: OpenEntry| OpenEntryView {
            id: entry.id,
            state: entry.state.word(),
        });
        let site_metrics = ranked.measurement.map(|measured| SiteMetricsView {
            site: measured.site,
            referring_domains: measured.figures.referring_domains.map(SiteReadingView::of),
            monthly_visits: measured.figures.monthly_visits.map(SiteReadingView::of),
        });
        Self {
            destination: DestinationSummaryView::of(ranked.playbook, now),
            score: ranked.score,
            reasons: ranked.reasons,
            eligibility: EligibilityView::of(ranked.eligibility),
            blocked_by: ranked.blocked_by.into_iter().map(BlockerView::of).collect(),
            submission,
            site_metrics,
        }
    }
}

/// A site the project's answers cite that no playbook covers.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationCandidate)]
pub(crate) struct CandidateView {
    /// Host of the cited site, without www.
    site: String,
    /// Citations of the site in the project's answer samples of the last 90 days.
    #[schema(minimum = 1)]
    citations: u64,
}

impl CandidateView {
    pub(crate) fn of(candidate: Candidate) -> Self {
        Self {
            site: candidate.site,
            citations: candidate.citations,
        }
    }
}

/// A catalog list that links to a list.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = LinkingList)]
pub(crate) struct LinkingView {
    id: String,
    name: String,
}

/// A GitHub list that lists of the catalog link to.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = LinkedList)]
pub(crate) struct LinkedListView {
    /// The linked list's GitHub repository, owner/name, as the linking list writes it.
    repository: String,
    #[schema(format = Uri)]
    url: String,
    /// The catalog lists whose file links to it.
    #[schema(min_items = 1)]
    linked_from: Vec<LinkingView>,
}

impl LinkedListView {
    pub(crate) fn of(list: LinkedList) -> Self {
        let linked_from = list
            .linked_from
            .into_iter()
            .map(|(id, name)| LinkingView { id, name });
        Self {
            repository: list.repository,
            url: list.url,
            linked_from: linked_from.collect(),
        }
    }
}

/// One page of a list.
fn page_of<T>(items: Vec<T>, paging: Paging) -> Vec<T> {
    let offset = usize::try_from(paging.offset()).unwrap_or(usize::MAX);
    let limit = usize::try_from(paging.limit()).unwrap_or(usize::MAX);
    items.into_iter().skip(offset).take(limit).collect()
}

fn unknown_goal() -> Problem {
    Problem::bad_request(UNKNOWN_GOAL)
}

/// What a ranking reads of a project: the product, every entry and what the research of the project says of sites.
pub(crate) struct Reading {
    pub(crate) product: Product,
    pub(crate) standing: Standing,
    pub(crate) taken: Vec<Taken>,
}

/// The entries of a project, the oldest first: id, destination and state.
pub(super) async fn entries_of(
    txn: &ever_pinler_db::TenantTxn,
    project: ProjectId,
) -> Result<Vec<Taken>, DbErr> {
    let rows: Vec<(Uuid, String, EntryState)> = entry::Entity::find()
        .select_only()
        .column(entry::Column::Id)
        .column(entry::Column::DestinationId)
        .column(entry::Column::State)
        .filter(entry::Column::ProjectId.eq(project.uuid()))
        .order_by_asc(entry::Column::CreatedAt)
        .order_by_asc(entry::Column::Id)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let taken = rows.into_iter().map(|(id, destination_id, state)| Taken {
        id: id.to_string(),
        destination_id,
        state,
    });
    Ok(taken.collect())
}

fn product_of(profile: ProductProfile) -> Product {
    Product {
        kind: profile.kind,
        categories: profile.categories,
        summary: profile.summary,
        facts: FactSource {
            repository: profile.facts,
            open_source: Some(profile.open_source),
        },
    }
}

/// The entries that are not closed, by destination; of two, the newer.
pub(super) fn open_entries(taken: &[Taken]) -> HashMap<String, OpenEntry> {
    let open = taken.iter().filter(|row| !CLOSED.contains(&row.state));
    let pairs = open.map(|row| {
        let entry = OpenEntry {
            id: row.id.clone(),
            state: row.state,
        };
        (row.destination_id.clone(), entry)
    });
    pairs.collect()
}

/// How often the project's answers cited each site, and the newest readings of these sites. Without the research of
/// the installation nothing was cited or measured.
async fn research_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
    sites: Vec<String>,
) -> ApiResult<(HashMap<String, u64>, HashMap<String, Figures>)> {
    let Ok(research) = cx.service::<dyn ResearchData>(scope).await else {
        return Ok((HashMap::new(), HashMap::new()));
    };
    let cited = research.cited_sites(call, project).await??;
    let cited = cited.into_iter().map(|site| (site.site, site.citations));
    let mut measured = HashMap::new();
    if !sites.is_empty() {
        let asked = SiteReadingsAsked {
            project,
            sites,
            until: None,
            own_site: None,
        };
        for readings in research.site_readings(call, asked).await?? {
            let figures = Figures {
                referring_domains: readings.referring_domains,
                monthly_visits: readings.monthly_visits,
            };
            measured.insert(readings.site, figures);
        }
    }
    Ok((cited.collect(), measured))
}

/// The product and the standing of a project, for its ranking. A project without a profile has none.
pub(crate) async fn reading(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    catalogue: &[Playbook],
) -> ApiResult<Reading> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    let profile = profiles::find(&txn, project).await?;
    let profile = profile.ok_or_else(no_profile)?;
    let taken = entries_of(&txn, project).await?;
    txn.rollback().await?;
    let product = product_of(profile);
    let scope = TenantScope::of(caller);
    let call = cx.call(&caller.workspace);
    let sites = sites_to_measure(catalogue, product.kind, cx.now());
    let (cited, measured) = research_of(cx, &scope, &call, project, sites).await?;
    let standing = Standing {
        open: open_entries(&taken),
        cited,
        measured,
    };
    Ok(Reading {
        product,
        standing,
        taken,
    })
}

/// Rank destinations for the product profile
///
/// Ranks by a working route and fit, never by popularity alone. Every score comes with the reasons behind it. At most
/// two sites of one operator stand among the first; its others follow at the end and say so.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/destination-recommendations",
    operation_id = "recommendDestinations",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project."), GoalAsked, Paging),
    responses((status = 200, description = "Successful response.", body = Vec<RecommendationView>))
)]
pub(crate) async fn recommend_destinations(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(asked): Query<GoalAsked>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<RecommendationView>>> {
    let goal = Goal::from_word(asked.goal.as_deref()).ok_or_else(unknown_goal)?;
    let catalogue = destinations(&cx)?;
    let Reading {
        product, standing, ..
    } = reading(&cx, &caller, id, catalogue.all()).await?;
    let now = cx.now();
    let ranked = rank(catalogue.all(), &product, &standing, goal, now);
    let shown = page_of(ranked, paging).into_iter();
    Ok(Json(
        shown
            .map(|item| RecommendationView::of(item, now))
            .collect(),
    ))
}

/// Suggest destinations in place of a removed or declined entry
///
/// The next destinations of the ranking, those of the same kind first, leaving out every destination the project
/// already has an entry for, does not qualify for or cannot use yet.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/{submissionId}/replacements",
    operation_id = "listSubmissionReplacements",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    responses((status = 200, description = "Successful response.", body = Vec<RecommendationView>))
)]
pub(crate) async fn list_submission_replacements(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<RecommendationView>>> {
    let catalogue = destinations(&cx)?;
    let Reading {
        product,
        standing,
        taken,
    } = reading(&cx, &caller, id, catalogue.all()).await?;
    let now = cx.now();
    let ranked = rank(catalogue.all(), &product, &standing, Goal::Fit, now);
    let chosen = replacements(ranked, catalogue.all(), &taken, &submission.to_string());
    let chosen = chosen.map_err(|why| match why {
        NoReplacements::Missing => entries::not_found(),
        NoReplacements::StillUsed => entries::conflict(NOT_REPLACEABLE),
    })?;
    let views = chosen
        .into_iter()
        .map(|item| RecommendationView::of(item, now));
    Ok(Json(views.collect()))
}

/// List cited sites the catalog has no playbook for
///
/// Sites the project's answers cite that no playbook covers yet, the most cited first. The person reviews one before
/// proposing it for the catalog.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/destination-candidates",
    operation_id = "listDestinationCandidates",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "Successful response.", body = Vec<CandidateView>))
)]
pub(crate) async fn list_destination_candidates(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<CandidateView>>> {
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let project = ProjectId::from(id);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let found = projects.find(&call, project).await??;
    let txn = cx.txn(&scope).await?;
    let profile = profiles::find(&txn, project).await?;
    txn.rollback().await?;
    let website = profile.and_then(|profile| profile.website_url);
    let owned = owned_hosts(&found.domain, website.as_deref());
    let catalogue = destinations(&cx)?;
    let (cited, _) = research_of(&cx, &scope, &call, project, Vec::new()).await?;
    let cited = cited
        .into_iter()
        .map(|(site, citations)| Candidate { site, citations });
    let found = candidates(cited, catalogue.all(), &owned);
    let shown = page_of(found, paging).into_iter();
    Ok(Json(shown.map(CandidateView::of).collect()))
}

/// List GitHub lists that prepared lists link to
///
/// Lists that the lists this project prepared entries for link to, read from each entry's newest preparation. The
/// person reviews one before proposing it for the catalog; nothing is read from GitHub for this.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/destination-candidates/lists",
    operation_id = "listLinkedLists",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "Successful response.", body = Vec<LinkedListView>))
)]
pub(crate) async fn list_linked_lists(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<LinkedListView>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let profile = profiles::find(&txn, project).await?;
    let readings = list_readings(&txn, project).await?;
    txn.rollback().await?;
    let catalogue = destinations(&cx)?;
    let repository = profile.and_then(|profile| profile.repository_url);
    let found = linked_lists(readings, catalogue.all(), repository.as_deref());
    let shown = page_of(found, paging).into_iter();
    Ok(Json(shown.map(LinkedListView::of).collect()))
}
