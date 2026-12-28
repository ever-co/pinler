// SPDX-License-Identifier: Apache-2.0
//! The figures of a project as they are answered.

use serde::Serialize;
use serde_json::Number;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::authority::Change;
use crate::tables::authority_reading;
use crate::tables::rank_point::{self, Standing};

/// The largest whole number a web page can count to without a gap.
const LARGEST_WHOLE: f64 = 9_007_199_254_740_991.0;

/// A number as it was measured: a whole one without a fraction.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the number was found whole and inside the range"
)]
pub(super) fn number(value: f64) -> Option<Number> {
    if value.fract() == 0.0 && value.abs() <= LARGEST_WHOLE {
        return Some(Number::from(value as i64));
    }
    Number::from_f64(value)
}

/// Aggregate evidence of a project.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Dashboard)]
pub(crate) struct DashboardView {
    /// How many days the window reaches back.
    pub(crate) days: i32,
    /// When the window starts.
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) since: OffsetDateTime,
    pub(crate) run_counts: RunCounts,
    /// The keywords measured in the window, the newest first.
    pub(crate) organic_ranks: Vec<RankView>,
    pub(crate) answer_coverage: Vec<CoverageView>,
    /// The hosts the answers of the window cited, the most cited first.
    pub(crate) citation_sources: Vec<SourceView>,
    /// The actions of the project by state, whenever they were made.
    pub(crate) recommendation_counts: ActionCounts,
    /// The newest backlink index measurement of the project's own site, whatever the window, or nothing.
    #[schema(required = true)]
    pub(crate) authority: Option<SiteAuthorityView>,
}

/// The runs started in the window, by state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = RunCounts)]
pub(crate) struct RunCounts {
    pub(crate) queued: i64,
    pub(crate) running: i64,
    pub(crate) completed: i64,
    pub(crate) failed: i64,
}

/// The actions of a project, by state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ActionCounts)]
pub(crate) struct ActionCounts {
    pub(crate) open: i64,
    pub(crate) in_progress: i64,
    pub(crate) implemented: i64,
    pub(crate) verified: i64,
    pub(crate) dismissed: i64,
}

/// Where a keyword stood in the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OrganicRank)]
pub(crate) struct RankView {
    pub(crate) provider_id: String,
    pub(crate) series: String,
    pub(crate) keyword: String,
    /// How often it was measured. Repeated imports and matching supplier receipts count once.
    pub(crate) samples: i64,
    pub(crate) ranked_samples: i64,
    #[schema(required = true)]
    pub(crate) best_position: Option<i32>,
    #[schema(required = true)]
    pub(crate) latest_position: Option<i32>,
    pub(crate) latest_evidence: RankEvidenceView,
}

/// The finding a newest position stands on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = RankEvidence)]
pub(crate) struct RankEvidenceView {
    pub(crate) run_id: Uuid,
    /// Zero-based index into the run observations.
    #[schema(minimum = 0)]
    pub(crate) index: i32,
    #[schema(inline)]
    pub(crate) status: Standing,
    /// Number of usable organic result URLs recorded.
    #[schema(minimum = 0, required = true)]
    pub(crate) returned: Option<i64>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) observed_at: OffsetDateTime,
    #[schema(inline)]
    pub(crate) date_source: DateSource,
}

/// Whose word a date is: the supplier's, or the start of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
#[schema(as = RankDateSource)]
pub(crate) enum DateSource {
    Supplier,
    Run,
}

impl From<rank_point::Model> for RankEvidenceView {
    fn from(row: rank_point::Model) -> Self {
        let date_source = match row.captured_at {
            Some(_) => DateSource::Supplier,
            None => DateSource::Run,
        };
        Self {
            run_id: row.run_id,
            index: row.position,
            status: row.standing,
            returned: row.returned,
            observed_at: row.measured_at,
            date_source,
        }
    }
}

/// What the answers of one engine and method say in the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AnswerCoverage)]
pub(crate) struct CoverageView {
    pub(crate) provider_id: String,
    #[schema(required = true)]
    pub(crate) engine: Option<String>,
    #[schema(required = true)]
    pub(crate) method: Option<String>,
    /// Returned answers in the measurement window. Repeated imports and matching supplier receipts count once.
    pub(crate) samples: i64,
    /// Successful checks that explicitly reported no answer on the surface. Failed requests and missing citation fields
    /// do not count.
    pub(crate) no_answer: i64,
    pub(crate) mention_known: i64,
    pub(crate) mentioned: i64,
    pub(crate) citation_known: i64,
    pub(crate) cited: i64,
}

/// A host the answers cited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CitationSource)]
pub(crate) struct SourceView {
    pub(crate) host: String,
    pub(crate) citations: i64,
}

/// What an index of links says of a site, and how it differs from the reading before it of the same supplier.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = SiteAuthority)]
pub(crate) struct SiteAuthorityView {
    pub(crate) site: String,
    pub(crate) latest: AuthorityReadingView,
    #[schema(required = true)]
    pub(crate) previous: Option<AuthorityReadingView>,
    #[schema(required = true)]
    pub(crate) change: Option<AuthorityChangeView>,
}

impl SiteAuthorityView {
    pub(super) fn of(
        latest: authority_reading::Model,
        previous: Option<authority_reading::Model>,
    ) -> Self {
        let change = previous.as_ref();
        let change = change.map(|previous| Change::between(&latest, previous).into());
        Self {
            site: latest.site.clone(),
            latest: latest.into(),
            previous: previous.map(Into::into),
            change,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AuthorityReading)]
pub(crate) struct AuthorityReadingView {
    pub(crate) run_id: Uuid,
    pub(crate) provider_id: String,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) measured_at: OffsetDateTime,
    /// The supplier's own domain rank, on rankScale.
    #[schema(value_type = Option<f64>, required = true)]
    pub(crate) rank: Option<Number>,
    #[schema(value_type = Option<Vec<f64>>, min_items = 2, max_items = 2, required = true)]
    pub(crate) rank_scale: Option<[Option<Number>; 2]>,
    #[schema(value_type = Option<i64>, required = true)]
    pub(crate) referring_domains: Option<Number>,
}

impl From<authority_reading::Model> for AuthorityReadingView {
    fn from(row: authority_reading::Model) -> Self {
        let scale = row.scale_low.zip(row.scale_high);
        Self {
            run_id: row.run_id,
            provider_id: row.provider_id,
            measured_at: row.measured_at,
            rank: row.rank.and_then(number),
            rank_scale: scale.map(|(lowest, highest)| [number(lowest), number(highest)]),
            referring_domains: row.referring_domains.and_then(number),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AuthorityChange)]
pub(crate) struct AuthorityChangeView {
    /// Null when either reading has no rank or the two scales differ.
    #[schema(value_type = Option<f64>, required = true)]
    pub(crate) rank: Option<Number>,
    #[schema(value_type = Option<i64>, required = true)]
    pub(crate) referring_domains: Option<Number>,
}

impl From<Change> for AuthorityChangeView {
    fn from(change: Change) -> Self {
        Self {
            rank: change.rank.and_then(number),
            referring_domains: change.referring_domains.and_then(number),
        }
    }
}
