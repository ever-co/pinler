// SPDX-License-Identifier: Apache-2.0
//! The headlines of the plan as the operations take and answer them.

use std::collections::HashMap;

use ever_pinler_text_rules::limits::content::{BRIEF, HEADLINE, SLUG};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value, json};
use time::OffsetDateTime;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::{Array, ArrayBuilder, Object, ObjectBuilder, SchemaType, Type};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::present;
use crate::gate::Rule;
use crate::headlines::Counts;
use crate::planned::Skipped;
use crate::settings::Settings;
use crate::tables::kinds::{AttemptState, HeadlineOrigin, HeadlineState, Period, SourceKind};
use crate::tables::{headline, writing_job};

/// The most headlines one request adds.
const MOST_ADDED: usize = 100;
const SLUG_PATTERN: &str = "^[a-z0-9]+(?:-[a-z0-9]+)*$";
const SLUG_SAID: &str = "Use lowercase letters, digits and single hyphens in the slug.";
const UNKNOWN_STATE: &str = "Unknown headline state.";

fn text_or_null(longest: usize) -> ObjectBuilder {
    ObjectBuilder::new()
        .schema_type(SchemaType::from_iter([Type::String, Type::Null]))
        .max_length(Some(longest))
}

/// What each added headline has. The module checks every one on its own and answers for each, so the request is not
/// refused for one that is wrong.
fn added_headlines() -> Array {
    let headline = ObjectBuilder::new()
        .schema_type(Type::String)
        .min_length(Some(1))
        .max_length(Some(HEADLINE));
    let slug = ObjectBuilder::new()
        .schema_type(Type::String)
        .min_length(Some(1))
        .max_length(Some(SLUG))
        .pattern(Some(SLUG_PATTERN))
        .description(Some("Made from the headline when left out."));
    let brief = text_or_null(BRIEF).description(Some("Instructions for the writer."));
    let item = ObjectBuilder::new()
        .property("headline", headline)
        .required("headline")
        .property("slug", slug)
        .property("brief", brief)
        .property("keyword", text_or_null(200))
        .extensions(Some(Extensions::from_iter([("x-as-sent", json!(true))])));
    ArrayBuilder::new()
        .items(item)
        .min_items(Some(1))
        .max_items(Some(MOST_ADDED))
        .build()
}

/// Headlines for the writing queue.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = AddContentHeadlinesInput)]
pub(crate) struct AddedInput {
    #[schema(schema_with = added_headlines)]
    pub(crate) headlines: Vec<Map<String, Value>>,
}

/// What changes about a headline. A member left out keeps its value.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ContentHeadlineUpdate)]
pub(crate) struct HeadlineUpdate {
    #[schema(nullable = false, min_length = 1, max_length = 160, extensions(("x-trim" = json!(true))))]
    pub(crate) headline: Option<String>,
    #[schema(
        nullable = false,
        min_length = 1,
        max_length = 100,
        pattern = "^[a-z0-9]+(?:-[a-z0-9]+)*$",
        extensions(("x-message" = json!(SLUG_SAID)))
    )]
    pub(crate) slug: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, max_length = 5000)]
    pub(crate) brief: Option<Option<String>>,
    #[schema(nullable = false)]
    pub(crate) prioritized: Option<bool>,
}

fn states() -> Object {
    let states = ["suggested", "scheduled", "declined", "writing", "written"];
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(states))
        .extensions(Some(Extensions::from_iter([(
            "x-message",
            json!(UNKNOWN_STATE),
        )])))
        .build()
}

/// Which headlines somebody wants.
#[derive(Debug, Clone, Copy, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct HeadlineFilter {
    /// Only headlines in this state.
    #[param(schema_with = states)]
    pub(crate) state: Option<HeadlineState>,
}

/// The research observation a suggested headline comes from.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = HeadlineEvidence)]
pub(crate) struct EvidenceView {
    pub(crate) run_id: Uuid,
    /// Observation kind, such as keyword or keyword-gap.
    pub(crate) kind: String,
    pub(crate) keyword: String,
    /// Monthly searches the provider reported.
    #[schema(value_type = Option<f64>, required = true)]
    pub(crate) volume: Option<Number>,
    #[schema(value_type = Option<f64>, required = true)]
    pub(crate) difficulty: Option<Number>,
    #[schema(required = true)]
    pub(crate) intent: Option<String>,
    /// The competitor that ranks for the keyword, for a keyword gap.
    pub(crate) competitor: Option<String>,
    /// That competitor's position.
    #[schema(value_type = Option<f64>)]
    pub(crate) position: Option<Number>,
    /// Monthly searches against difficulty, half again for a competitor gap. Higher is a better opportunity.
    #[schema(value_type = f64, required = false, minimum = 0)]
    pub(crate) score: Option<Number>,
}

/// The news story or the video a headline is written from. Its values come from the research run, never from the request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = HeadlineSource)]
pub(crate) struct SourceView {
    pub(crate) kind: SourceKind,
    /// The story page, or the watch address of the video.
    #[schema(format = Uri)]
    pub(crate) url: String,
    pub(crate) title: String,
    /// The publisher of the story, or the channel of the video.
    #[schema(required = true)]
    pub(crate) publisher: Option<String>,
    /// Null for a video.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) published_at: Option<OffsetDateTime>,
    /// The news search or video reading it came from.
    pub(crate) run_id: Uuid,
}

/// A headline of the plan.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentHeadline)]
pub(crate) struct HeadlineView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    #[schema(max_length = 160)]
    pub(crate) headline: String,
    #[schema(max_length = 100)]
    pub(crate) slug: String,
    /// Instructions for the writer.
    #[schema(required = true)]
    pub(crate) brief: Option<String>,
    #[schema(required = true)]
    pub(crate) keyword: Option<String>,
    /// Suggested by Pinler from research, or added by a person or an agent.
    pub(crate) origin: HeadlineOrigin,
    #[schema(required = true)]
    pub(crate) evidence: Option<EvidenceView>,
    /// The story the article reports on, for a headline planned from a news search.
    #[schema(required = true)]
    pub(crate) source: Option<SourceView>,
    pub(crate) state: HeadlineState,
    pub(crate) prioritized: bool,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) scheduled_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) decided_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) updated_at: OffsetDateTime,
}

impl From<headline::Model> for HeadlineView {
    fn from(row: headline::Model) -> Self {
        Self {
            evidence: evidence_of(&row),
            source: source_of(&row),
            id: row.id,
            project_id: row.project_id,
            headline: row.headline,
            slug: row.slug,
            brief: row.brief,
            keyword: row.keyword,
            origin: row.origin,
            state: row.state,
            prioritized: row.prioritized,
            scheduled_at: row.scheduled_at,
            decided_at: row.decided_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

fn evidence_of(row: &headline::Model) -> Option<EvidenceView> {
    let run_id = row.evidence_run_id?;
    Some(EvidenceView {
        run_id,
        kind: row.evidence_kind.clone().unwrap_or_default(),
        keyword: row.evidence_keyword.clone().unwrap_or_default(),
        volume: row.volume.and_then(plain_number),
        difficulty: row.difficulty.and_then(plain_number),
        intent: row.intent.clone(),
        competitor: row.competitor.clone(),
        position: row.competitor_position.and_then(plain_number),
        score: row.score.and_then(plain_number),
    })
}

fn source_of(row: &headline::Model) -> Option<SourceView> {
    Some(SourceView {
        kind: row.source_kind?,
        url: row.source_url.clone()?,
        title: row.source_title.clone()?,
        publisher: row.source_publisher.clone(),
        published_at: row.source_published_at,
        run_id: row.source_run_id?,
    })
}

/// A number as the old API wrote it: a whole one without a fraction.
fn plain_number(number: f64) -> Option<Number> {
    const LARGEST_WHOLE: f64 = 9_007_199_254_740_992.0;
    if number.fract() == 0.0 && number.abs() <= LARGEST_WHOLE {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "it is whole and within the limit"
        )]
        return Some(Number::from(number as i64));
    }
    Number::from_f64(number)
}

/// A headline that was not stored, with the reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SkippedHeadline)]
pub(crate) struct SkippedView {
    /// Position of the item in the request.
    pub(crate) index: usize,
    #[schema(required = true)]
    pub(crate) headline: Option<String>,
    #[schema(inline)]
    pub(crate) code: Rule,
    pub(crate) reason: String,
}

impl SkippedView {
    pub(crate) fn of(index: usize, skipped: Skipped) -> Self {
        Self {
            index,
            headline: skipped.headline,
            code: skipped.refusal.rule,
            reason: skipped.refusal.reason,
        }
    }
}

/// How many headlines were stored and skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct AddedSummary {
    pub(crate) inserted: usize,
    pub(crate) skipped: usize,
}

/// What became of each headline of a request.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = AddContentHeadlinesResult)]
pub(crate) struct AddedView {
    pub(crate) inserted: Vec<HeadlineView>,
    pub(crate) skipped: Vec<SkippedView>,
    #[schema(inline)]
    pub(crate) summary: AddedSummary,
}

/// How many articles are written in each period.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct PaceView {
    #[schema(minimum = 0)]
    pub(crate) count: i32,
    pub(crate) period: Period,
}

/// How many headlines are in each state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct CountsView {
    pub(crate) suggested: u64,
    pub(crate) scheduled: u64,
    pub(crate) declined: u64,
    pub(crate) writing: u64,
    pub(crate) written: u64,
    /// Scheduled headlines marked to go first.
    pub(crate) prioritized: u64,
}

impl From<Counts> for CountsView {
    fn from(counts: Counts) -> Self {
        Self {
            suggested: counts.suggested,
            scheduled: counts.scheduled,
            declined: counts.declined,
            writing: counts.writing,
            written: counts.written,
            prioritized: counts.prioritized,
        }
    }
}

/// Where Pinler's own writing of a headline stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WritingView {
    pub(crate) state: AttemptState,
    pub(crate) writer_id: String,
    #[schema(required = true)]
    pub(crate) error: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) requested_at: OffsetDateTime,
}

impl From<writing_job::Model> for WritingView {
    fn from(row: writing_job::Model) -> Self {
        Self {
            state: row.state,
            writer_id: row.writer_id,
            error: row.error,
            requested_at: row.requested_at,
        }
    }
}

/// A headline of the queue with its place.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub(crate) struct QueuedView {
    /// Counted from the start of the queue.
    #[schema(minimum = 1)]
    pub(crate) position: u64,
    #[serde(flatten)]
    pub(crate) headline: HeadlineView,
    /// Where Pinler's own writing of this headline stands, or null when it was never asked.
    #[schema(inline, required = true)]
    pub(crate) writing: Option<WritingView>,
}

/// The headlines in the order their articles will be written.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = ContentQueue)]
pub(crate) struct QueueView {
    #[schema(inline)]
    pub(crate) pace: PaceView,
    pub(crate) autopilot: bool,
    #[schema(inline)]
    pub(crate) counts: CountsView,
    #[schema(inline)]
    pub(crate) items: Vec<QueuedView>,
}

impl QueueView {
    pub(crate) fn of(
        settings: &Settings,
        counts: Counts,
        rows: Vec<headline::Model>,
        mut attempts: HashMap<Uuid, writing_job::Model>,
        offset: u64,
    ) -> Self {
        let items = (offset + 1..).zip(rows).map(|(position, row)| QueuedView {
            position,
            writing: attempts.remove(&row.id).map(WritingView::from),
            headline: row.into(),
        });
        Self {
            pace: PaceView {
                count: settings.choices.pace_count,
                period: settings.choices.pace_period,
            },
            autopilot: settings.choices.autopilot,
            counts: counts.into(),
            items: items.collect(),
        }
    }
}
