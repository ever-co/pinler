// SPDX-License-Identifier: Apache-2.0
//! What the operations answer, as the old API wrote it.

use ever_pinler_host_rules::page::is_site_address;
use ever_pinler_research_api::{HistoricalCost, Route, ScheduleId, Tracked};
use ever_pinler_research_data_api::{CitedPage, PageOwner};
use serde::Serialize;
use serde_json::Number;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::targeting::TargetingReason;
use crate::domain::product::host_of;
use crate::domain::prospects::RefusedLine;
use crate::domain::questions::{Source, Suggestion};
use crate::domain::reasons::{Reading, Reason, ReasonKind};
use crate::prospects::Counts;
use crate::settings::left_out;
use crate::tables::kinds::{PageState, ProspectState};
use crate::tables::{page_check, prospect, settings};

/// An answer route that asks a question on a schedule.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BuyerQuestionRoute)]
pub(crate) struct RouteView {
    /// The Watchlist item that holds the question.
    watch_id: Uuid,
    provider_id: String,
    #[schema(required = true)]
    engine: Option<String>,
    #[schema(required = true)]
    model: Option<String>,
    /// Null when nothing runs it on a schedule.
    #[schema(required = true)]
    schedule_id: Option<Uuid>,
    #[schema(required = true)]
    interval_minutes: Option<u32>,
    #[schema(required = true)]
    enabled: Option<bool>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    next_run_at: Option<OffsetDateTime>,
}

impl From<Route> for RouteView {
    fn from(route: Route) -> Self {
        Self {
            watch_id: route.watch.uuid(),
            provider_id: route.provider,
            engine: route.engine,
            model: route.model,
            schedule_id: route.schedule.map(ScheduleId::uuid),
            interval_minutes: route.interval_minutes,
            enabled: route.enabled,
            next_run_at: route.next_run_at,
        }
    }
}

/// A question with the answer routes that ask it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = BuyerQuestion)]
pub(crate) struct QuestionView {
    pub(crate) question: String,
    pub(crate) routes: Vec<RouteView>,
}

/// The buyer questions of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BuyerQuestions)]
pub(crate) struct QuestionsView {
    /// 0 until the first save.
    #[schema(minimum = 0)]
    pub(crate) revision: i32,
    /// Competing sites as hosts.
    pub(crate) competitors: Vec<String>,
    pub(crate) questions: Vec<QuestionView>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) updated_at: Option<OffsetDateTime>,
    /// Why no question shows its routes, when they could not be read. Left out when they were.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = String, required = false, nullable = false)]
    pub(crate) routes_problem: Option<&'static str>,
}

/// The buyer questions after a save.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = SavedBuyerQuestions)]
pub(crate) struct SavedQuestionsView {
    #[serde(flatten)]
    pub(crate) saved: QuestionsView,
    /// The schedules of removed questions this save paused.
    pub(crate) paused: u64,
}

/// What a suggestion was made from.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BuyerQuestionSource)]
pub(crate) enum SourceView {
    Keyword,
    Category,
    Competitor,
}

/// A question worth asking.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BuyerQuestionSuggestion)]
pub(crate) struct SuggestionView {
    question: String,
    source: SourceView,
    /// The keyword, category or competitor the question comes from.
    basis: String,
    /// The keyword research run, for a keyword.
    #[schema(value_type = Option<Uuid>, required = true)]
    run_id: Option<String>,
    /// The keyword's search volume when the research gave one.
    #[schema(value_type = Option<f64>, required = true)]
    volume: Option<Number>,
}

impl From<Suggestion> for SuggestionView {
    fn from(suggestion: Suggestion) -> Self {
        let source = match suggestion.source {
            Source::Keyword => SourceView::Keyword,
            Source::Category => SourceView::Category,
            Source::Competitor => SourceView::Competitor,
        };
        Self {
            question: suggestion.question,
            source,
            basis: suggestion.basis,
            run_id: suggestion.run_id,
            volume: suggestion.volume,
        }
    }
}

/// How much there was to suggest from.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BuyerQuestionSources)]
pub(crate) struct SourcesView {
    pub(crate) keyword_runs: usize,
    pub(crate) categories: usize,
    pub(crate) competitors: usize,
    /// Why no keyword research was used, when it could not be read. Left out when it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = String, required = false, nullable = false)]
    pub(crate) keywords_problem: Option<&'static str>,
}

/// Suggested questions. Nothing is saved.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = BuyerQuestionSuggestions)]
pub(crate) struct SuggestionsView {
    pub(crate) suggestions: Vec<SuggestionView>,
    pub(crate) sources: SourcesView,
}

/// Supplier cost of recent runs in one series.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = BuyerQuestionCost)]
pub(crate) struct CostView {
    currency: String,
    samples: u32,
    minimum: f64,
    maximum: f64,
    mean: f64,
}

impl From<HistoricalCost> for CostView {
    fn from(cost: HistoricalCost) -> Self {
        Self {
            currency: cost.currency,
            samples: cost.samples,
            minimum: cost.minimum,
            maximum: cost.maximum,
            mean: cost.mean,
        }
    }
}

/// What one run is planned to use.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BuyerQuestionEstimate)]
pub(crate) struct EstimateView {
    /// Budget units one run reserves.
    pub(crate) metered_runs: u8,
    #[schema(required = true)]
    pub(crate) planned_calls: Option<u64>,
    /// Supplier cost of recent runs in the same series, when known.
    #[schema(required = true)]
    pub(crate) cost: Option<CostView>,
}

/// A question with the Watchlist item and the schedule that ask it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TrackedBuyerQuestion)]
pub(crate) struct TrackedView {
    question: String,
    watch_id: Uuid,
    schedule_id: Uuid,
}

impl From<Tracked> for TrackedView {
    fn from(tracked: Tracked) -> Self {
        Self {
            question: tracked.question,
            watch_id: tracked.watch.uuid(),
            schedule_id: tracked.schedule.uuid(),
        }
    }
}

/// What asking the questions on a schedule does, or did.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BuyerQuestionTracking)]
pub(crate) struct TrackingView {
    pub(crate) provider_id: String,
    /// The revision of the buyer questions this answer counts.
    #[schema(minimum = 1)]
    pub(crate) revision: i32,
    pub(crate) questions: usize,
    /// Questions not yet asked on a schedule on this route with these options.
    pub(crate) to_track: usize,
    /// Questions already asked on this route whose schedule still has an older product name or competitors, among
    /// alreadyTracked.
    pub(crate) to_update: usize,
    /// Questions already asked on a schedule on this route with these options.
    pub(crate) already_tracked: usize,
    pub(crate) interval_minutes: u32,
    /// Runs the new schedules make in 30 days, to one decimal, so a rare schedule still shows, such as 0.1 for one
    /// question asked once a year.
    #[schema(minimum = 0)]
    pub(crate) runs_per30_days: f64,
    pub(crate) estimate: EstimateView,
    /// The questions this call scheduled.
    pub(crate) tracked: Vec<TrackedView>,
    /// The questions whose schedule this call gave the current product name and competitors.
    pub(crate) updated: Vec<TrackedView>,
}

/// What the last reading of a page found.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CitedPageCheck)]
pub(crate) struct CheckView {
    state: PageState,
    /// A link to the product's site or repository.
    links_product: bool,
    /// The visible text names the product, its site or its repository.
    mentions_product: bool,
    competitors_linked: Vec<String>,
    competitors_mentioned: Vec<String>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    checked_at: OffsetDateTime,
}

impl From<page_check::Model> for CheckView {
    fn from(check: page_check::Model) -> Self {
        Self {
            state: check.state,
            links_product: check.links_product,
            mentions_product: check.mentions_product,
            competitors_linked: check.competitors_linked,
            competitors_mentioned: check.competitors_mentioned,
            checked_at: check.checked_at,
        }
    }
}

/// Whose a cited page is.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CitedPageOwner)]
pub(crate) enum OwnerView {
    Project,
    Competitor,
    Other,
}

/// The latest citation of a page, in its run's observations.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CitedPageEvidence)]
pub(crate) struct EvidenceView {
    run_id: Uuid,
    #[schema(minimum = 0)]
    observation: u32,
}

/// A page answers cited.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CitedPage)]
pub(crate) struct CitedPageView {
    #[schema(pattern = "^[0-9a-f]{64}$")]
    page_id: String,
    #[schema(format = Uri)]
    url: String,
    #[schema(required = true)]
    host: Option<String>,
    /// The title the latest answer gave the source.
    #[schema(required = true)]
    title: Option<String>,
    citations: u64,
    question_count: u64,
    #[schema(max_items = 10)]
    questions: Vec<String>,
    engines: Vec<String>,
    owner: OwnerView,
    #[schema(required = true)]
    competitor: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    first_cited_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    last_cited_at: OffsetDateTime,
    evidence: EvidenceView,
    /// The latest reading of the page, if any.
    #[schema(required = true)]
    check: Option<CheckView>,
}

impl CitedPageView {
    pub(crate) fn of(page: CitedPage, check: Option<page_check::Model>) -> Self {
        let owner = match page.owner {
            PageOwner::Project => OwnerView::Project,
            PageOwner::Competitor => OwnerView::Competitor,
            PageOwner::Other => OwnerView::Other,
        };
        let is_theirs = page.owner == PageOwner::Competitor;
        Self {
            page_id: page.page_id,
            host: host_of(&page.url),
            url: page.url,
            title: page.title,
            citations: page.citations,
            question_count: page.question_count,
            questions: page.questions,
            engines: page.engines,
            owner,
            competitor: page.competitor.filter(|_| is_theirs),
            first_cited_at: page.first_cited_at,
            last_cited_at: page.last_cited_at,
            evidence: EvidenceView {
                run_id: page.run.uuid(),
                observation: page.observation,
            },
            check: check.map(CheckView::from),
        }
    }
}

/// One page of the list of cited pages.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = CitedPages)]
pub(crate) struct CitedPagesView {
    pub(crate) days: u32,
    pub(crate) total: u64,
    pub(crate) limit: u64,
    pub(crate) offset: u64,
    pub(crate) pages: Vec<CitedPageView>,
}

/// What one reading of a cited page found.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CitedPageReading)]
pub(crate) struct ReadingView {
    pub(crate) page_id: String,
    #[schema(format = Uri)]
    pub(crate) url: String,
    pub(crate) check: CheckView,
}

/// A page or site worth asking for a mention.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Prospect)]
pub(crate) struct ProspectView {
    id: Uuid,
    #[schema(format = Uri)]
    address: String,
    host: String,
    /// The address stands for the whole site.
    site: bool,
    #[schema(required = true)]
    title: Option<String>,
    state: ProspectState,
    #[schema(required = true)]
    skip_reason: Option<String>,
    reasons: Vec<Reason>,
    #[schema(required = true)]
    reading: Option<Reading>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    updated_at: OffsetDateTime,
}

impl From<prospect::Model> for ProspectView {
    fn from(row: prospect::Model) -> Self {
        Self {
            id: row.id,
            site: is_site_address(&row.address),
            address: row.address,
            host: row.host,
            title: row.title,
            state: row.state,
            skip_reason: row.skip_reason,
            reasons: row.reasons.0,
            reading: row.reading.map(|reading| reading.0),
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// How many prospects are in each state.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[schema(as = ProspectCounts)]
pub(crate) struct ProspectCountsView {
    open: u64,
    shortlisted: u64,
    skipped: u64,
}

impl From<Counts> for ProspectCountsView {
    fn from(counts: Counts) -> Self {
        Self {
            open: counts.open,
            shortlisted: counts.shortlisted,
            skipped: counts.skipped,
        }
    }
}

/// One page of the prospects of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = ProspectList)]
pub(crate) struct ProspectsView {
    pub(crate) total: u64,
    pub(crate) limit: u64,
    pub(crate) offset: u64,
    pub(crate) counts: ProspectCountsView,
    pub(crate) prospects: Vec<ProspectView>,
}

/// What a search for prospects did.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ProspectRefresh)]
pub(crate) struct ProspectRefreshView {
    pub(crate) added: u64,
    /// Known prospects that got a new reason, title or reading.
    pub(crate) updated: u64,
    /// Open prospects skipped because the targeting leaves out every reason they were found for.
    pub(crate) left_out: usize,
}

/// A pasted line that was not added.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = RefusedProspectLine)]
pub(crate) struct RefusedLineView {
    line: String,
    reason: String,
}

impl From<RefusedLine> for RefusedLineView {
    fn from(refused: RefusedLine) -> Self {
        Self {
            line: refused.line,
            reason: refused.reason,
        }
    }
}

/// What an import did.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = ProspectImport)]
pub(crate) struct ProspectImportView {
    pub(crate) added: u64,
    pub(crate) updated: u64,
    pub(crate) refused: Vec<RefusedLineView>,
}

/// What a project wants of its prospects.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachTargeting)]
pub(crate) struct TargetingView {
    /// 0 until the first save.
    #[schema(minimum = 0)]
    revision: i32,
    /// Reasons to leave out. Leaves you out is not among them: it follows the reading of a page found for another reason.
    #[schema(value_type = Vec<TargetingReason>, inline)]
    skip_reasons: Vec<&'static str>,
    /// Language codes to keep. Empty keeps every language.
    languages: Vec<String>,
    blocked_domains: Vec<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    updated_at: Option<OffsetDateTime>,
}

impl TargetingView {
    pub(crate) fn of(row: Option<settings::Model>) -> Self {
        let Some(row) = row else {
            return Self {
                revision: 0,
                skip_reasons: Vec::new(),
                languages: Vec::new(),
                blocked_domains: Vec::new(),
                updated_at: None,
            };
        };
        let kinds = left_out(&row.skip_reasons).into_iter();
        Self {
            revision: row.targeting_revision,
            skip_reasons: kinds.map(ReasonKind::as_str).collect(),
            languages: row.languages,
            blocked_domains: row.blocked_sites,
            updated_at: row.changed_at,
        }
    }
}

/// Sites never to approach.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = BlockedDomains)]
pub(crate) struct BlockedView {
    pub(crate) domains: Vec<String>,
}

/// Sites never to approach, after some were added.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = BlockedDomainsResult)]
pub(crate) struct BlockingView {
    pub(crate) domains: Vec<String>,
    /// Prospects skipped because their site is now blocked.
    pub(crate) skipped: usize,
}
