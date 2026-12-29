// SPDX-License-Identifier: Apache-2.0
//! What the operations answer and read, with the names and members of the old API: a run with its findings, a brief, an
//! estimate, a schedule, a check of the watchlist, an action, and the requests that make them.

use ever_pinler_research_provider_api::{Cost, Observation, Recommendation};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use time::{OffsetDateTime, Time, Weekday};
use utoipa::ToSchema;
use utoipa::openapi::RefOr;
use utoipa::openapi::schema::{AdditionalProperties, ObjectBuilder, Schema, SchemaType, Type};
use uuid::Uuid;

use crate::actions::Change;
use crate::clock::ChosenTime;
use crate::tables::{action, brief, estimate, run, schedule, watch};

/// What a request of a run names: the supplier, its operation and the values of its form.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ResearchRequest)]
pub(crate) struct ResearchRequest {
    #[schema(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    pub(crate) provider_id: String,
    #[schema(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    pub(crate) capability: String,
    #[schema(schema_with = form_values)]
    pub(crate) input: Map<String, Value>,
}

/// The run a brief is made of.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = BriefRequest)]
pub(crate) struct BriefRequest {
    pub(crate) run_id: Uuid,
}

/// Where a run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = RunStatus)]
pub(crate) enum RunStatusView {
    Queued,
    Running,
    Completed,
    Failed,
}

impl From<run::Status> for RunStatusView {
    fn from(status: run::Status) -> Self {
        match status {
            run::Status::Queued => Self::Queued,
            run::Status::Running => Self::Running,
            run::Status::Completed => Self::Completed,
            run::Status::Failed => Self::Failed,
        }
    }
}

impl From<RunStatusView> for run::Status {
    fn from(status: RunStatusView) -> Self {
        match status {
            RunStatusView::Queued => Self::Queued,
            RunStatusView::Running => Self::Running,
            RunStatusView::Completed => Self::Completed,
            RunStatusView::Failed => Self::Failed,
        }
    }
}

/// A text, a number or nothing, as the supplier wrote it.
/// An object whose members the supplier decides: the values of a form, or the details of a finding.
fn form_values() -> RefOr<Schema> {
    let object = ObjectBuilder::new().schema_type(Type::Object);
    let any = AdditionalProperties::FreeForm(true);
    object.additional_properties(Some(any)).build().into()
}

/// 1 when a run counts against the month, else 0.
fn zero_or_one() -> RefOr<Schema> {
    let number = ObjectBuilder::new().schema_type(Type::Integer);
    number.enum_values(Some([0, 1])).build().into()
}

fn observed_value() -> RefOr<Schema> {
    let types = SchemaType::from_iter([Type::String, Type::Number, Type::Null]);
    ObjectBuilder::new().schema_type(types).build().into()
}

/// One thing a run saw.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = Observation)]
pub(crate) struct ObservationView {
    pub(crate) kind: String,
    pub(crate) label: String,
    #[schema(schema_with = observed_value, required = true)]
    pub(crate) value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(schema_with = form_values)]
    pub(crate) details: Option<Map<String, Value>>,
}

impl From<Observation> for ObservationView {
    fn from(observation: Observation) -> Self {
        let value = observation.value.map(|value| match value {
            ever_pinler_research_provider_api::Observed::Number(number) => Value::Number(number),
            ever_pinler_research_provider_api::Observed::Text(text) => Value::String(text),
        });
        Self {
            kind: observation.kind,
            label: observation.label,
            value,
            url: observation.url,
            details: observation.details,
        }
    }
}

/// How urgent a recommendation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = RecommendationPriority)]
pub(crate) enum PriorityView {
    High,
    Medium,
    Low,
}

/// Something to do that a run advises, with the places of the observations that show why.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = Recommendation)]
pub(crate) struct RecommendationView {
    pub(crate) title: String,
    pub(crate) reason: String,
    pub(crate) evidence: Vec<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) priority: Option<PriorityView>,
}

impl From<Recommendation> for RecommendationView {
    fn from(recommendation: Recommendation) -> Self {
        use ever_pinler_research_provider_api::Priority;
        let priority = recommendation.priority.map(|priority| match priority {
            Priority::High => PriorityView::High,
            Priority::Medium => PriorityView::Medium,
            Priority::Low => PriorityView::Low,
        });
        Self {
            title: recommendation.title,
            reason: recommendation.reason,
            evidence: recommendation.evidence,
            priority,
        }
    }
}

/// What a run cost at the supplier.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = Cost)]
pub(crate) struct CostView {
    #[schema(value_type = f64)]
    pub(crate) amount: serde_json::Number,
    pub(crate) currency: String,
}

impl From<Cost> for CostView {
    fn from(cost: Cost) -> Self {
        Self {
            amount: cost.amount,
            currency: cost.currency,
        }
    }
}

/// A run with what it found.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Run)]
pub(crate) struct RunView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    #[schema(required = true)]
    pub(crate) schedule_id: Option<Uuid>,
    pub(crate) provider_id: String,
    pub(crate) capability: String,
    #[schema(schema_with = form_values)]
    pub(crate) input: Map<String, Value>,
    pub(crate) series: String,
    pub(crate) status: RunStatusView,
    #[schema(required = true)]
    pub(crate) error: Option<String>,
    pub(crate) observations: Vec<ObservationView>,
    pub(crate) recommendations: Vec<RecommendationView>,
    #[schema(required = true)]
    pub(crate) cost: Option<CostView>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) started_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) completed_at: Option<OffsetDateTime>,
}

/// The findings a row keeps, as the supplier gave them. A row the module wrote always reads; anything else reads as
/// nothing found.
pub(crate) fn findings_of(
    row: &run::Model,
) -> (Vec<Observation>, Vec<Recommendation>, Option<Cost>) {
    let observations = serde_json::from_value(row.observations.clone()).unwrap_or_default();
    let recommendations = serde_json::from_value(row.recommendations.clone()).unwrap_or_default();
    let cost = row
        .cost
        .clone()
        .and_then(|cost| serde_json::from_value(cost).ok());
    (observations, recommendations, cost)
}

fn object_of(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

impl From<run::Model> for RunView {
    fn from(row: run::Model) -> Self {
        let (observations, recommendations, cost) = findings_of(&row);
        Self {
            id: row.id,
            project_id: row.project_id,
            schedule_id: row.schedule_id,
            provider_id: row.provider_id,
            capability: row.capability,
            input: object_of(&row.input),
            series: row.series,
            status: row.status.into(),
            error: row.error,
            observations: observations.into_iter().map(Into::into).collect(),
            recommendations: recommendations.into_iter().map(Into::into).collect(),
            cost: cost.map(Into::into),
            created_at: row.created_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
        }
    }
}

/// Two completed runs of one series.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = Comparison)]
pub(crate) struct ComparisonView {
    pub(crate) series: String,
    pub(crate) current: RunView,
    pub(crate) baseline: RunView,
}

/// A brief of a completed run, with what the run found.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Brief)]
pub(crate) struct BriefView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) run_id: Uuid,
    pub(crate) title: String,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
    pub(crate) recommendations: Vec<RecommendationView>,
    pub(crate) observations: Vec<ObservationView>,
}

impl BriefView {
    pub(crate) fn of(brief: brief::Model, run: &run::Model) -> Self {
        let (observations, recommendations, _) = findings_of(run);
        Self {
            id: brief.id,
            project_id: brief.project_id,
            run_id: brief.run_id,
            title: brief.title,
            created_at: brief.created_at,
            recommendations: recommendations.into_iter().map(Into::into).collect(),
            observations: observations.into_iter().map(Into::into).collect(),
        }
    }
}

/// What runs of a series cost, when every one of them names the same currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[schema(as = HistoricalCost)]
pub(crate) struct HistoricalCost {
    pub(crate) currency: String,
    pub(crate) samples: u32,
    pub(crate) minimum: f64,
    pub(crate) maximum: f64,
    pub(crate) mean: f64,
}

/// An estimate of one run of an operation.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Estimate)]
pub(crate) struct EstimateView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) provider_id: String,
    pub(crate) capability: String,
    pub(crate) series: String,
    #[schema(schema_with = zero_or_one)]
    pub(crate) metered_runs: i32,
    /// Maximum supplier calls for a per-call operation. Null for operations without a call plan.
    #[schema(required = true, minimum = 1)]
    pub(crate) planned_calls: Option<i32>,
    #[schema(required = true)]
    pub(crate) cost: Option<HistoricalCost>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
}

impl From<estimate::Model> for EstimateView {
    fn from(row: estimate::Model) -> Self {
        let cost = row.cost.and_then(|cost| serde_json::from_value(cost).ok());
        Self {
            id: row.id,
            project_id: row.project_id,
            provider_id: row.provider_id,
            capability: row.capability,
            series: row.series,
            metered_runs: row.metered_runs,
            planned_calls: row.planned_calls,
            cost,
            created_at: row.created_at,
        }
    }
}

/// So many of what a supplier counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ResearchPriceAmount)]
pub(crate) struct AmountView {
    pub(crate) amount: u64,
    pub(crate) unit: String,
}

/// What one run would use of the supplier and of the month, read without storing anything.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ResearchPrice)]
pub(crate) struct PriceView {
    pub(crate) provider_id: String,
    pub(crate) capability: String,
    pub(crate) series: String,
    /// 1 when the run counts against the month, else 0.
    #[schema(schema_with = zero_or_one)]
    pub(crate) metered_runs: u8,
    /// Maximum supplier calls for a per-call operation. Null for operations without a call plan.
    #[schema(required = true, minimum = 1)]
    pub(crate) planned_calls: Option<u64>,
    /// The most the run uses, in what the supplier counts. Empty when it counts nothing.
    pub(crate) most: Vec<AmountView>,
    /// The most the run costs in US dollars, from the price of one call of the supplier. Null when nobody checked the
    /// supplier's price.
    #[schema(required = true, minimum = 0)]
    pub(crate) most_usd: Option<f64>,
    /// What earlier runs of the series cost, when every one of them names the same currency.
    #[schema(required = true)]
    pub(crate) cost: Option<HistoricalCost>,
}

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
#[schema(as = Weekday)]
pub(crate) enum WeekdayView {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl From<WeekdayView> for Weekday {
    fn from(day: WeekdayView) -> Self {
        match day {
            WeekdayView::Monday => Self::Monday,
            WeekdayView::Tuesday => Self::Tuesday,
            WeekdayView::Wednesday => Self::Wednesday,
            WeekdayView::Thursday => Self::Thursday,
            WeekdayView::Friday => Self::Friday,
            WeekdayView::Saturday => Self::Saturday,
            WeekdayView::Sunday => Self::Sunday,
        }
    }
}

impl From<Weekday> for WeekdayView {
    fn from(day: Weekday) -> Self {
        match day {
            Weekday::Monday => Self::Monday,
            Weekday::Tuesday => Self::Tuesday,
            Weekday::Wednesday => Self::Wednesday,
            Weekday::Thursday => Self::Thursday,
            Weekday::Friday => Self::Friday,
            Weekday::Saturday => Self::Saturday,
            Weekday::Sunday => Self::Sunday,
        }
    }
}

/// When a schedule runs on the days it runs on, on the clock of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ScheduleTime)]
pub(crate) struct ScheduleTime {
    /// Hours and minutes, such as 08:00.
    #[schema(pattern = "^([01][0-9]|2[0-3]):[0-5][0-9]$")]
    pub(crate) time: String,
    /// The day of the week, for an interval of whole weeks.
    #[serde(
        default,
        deserialize_with = "given",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(nullable = false)]
    pub(crate) weekday: Option<WeekdayView>,
}

impl ScheduleTime {
    /// None: it is no time of a day.
    pub(crate) fn chosen(&self) -> Option<ChosenTime> {
        let (hours, minutes) = self.time.split_once(':')?;
        let time = Time::from_hms(hours.parse().ok()?, minutes.parse().ok()?, 0).ok()?;
        let weekday = self.weekday.map(Into::into);
        Some(ChosenTime { time, weekday })
    }
}

impl From<ChosenTime> for ScheduleTime {
    fn from(chosen: ChosenTime) -> Self {
        Self {
            time: format!("{:02}:{:02}", chosen.time.hour(), chosen.time.minute()),
            weekday: chosen.weekday.map(Into::into),
        }
    }
}

/// A run to repeat, and how many minutes lie between two runs.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ScheduleRequest)]
pub(crate) struct ScheduleRequest {
    #[schema(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    pub(crate) provider_id: String,
    #[schema(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    pub(crate) capability: String,
    #[schema(schema_with = form_values)]
    pub(crate) input: Map<String, Value>,
    #[schema(minimum = 15, maximum = 525_600)]
    pub(crate) interval_minutes: i32,
    /// When it runs, for an interval of whole days. Left out, the first run is one interval from now.
    #[serde(default, deserialize_with = "given")]
    #[schema(nullable = false)]
    pub(crate) at: Option<ScheduleTime>,
}

/// How many minutes lie between two runs of a saved check.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = WatchScheduleRequest)]
pub(crate) struct WatchScheduleRequest {
    #[schema(minimum = 15, maximum = 525_600)]
    pub(crate) interval_minutes: i32,
    /// When it runs, for an interval of whole days. Left out, the first run is one interval from now.
    #[serde(default, deserialize_with = "given")]
    #[schema(nullable = false)]
    pub(crate) at: Option<ScheduleTime>,
}

/// Whether a schedule runs.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ToggleSchedule)]
pub(crate) struct ToggleSchedule {
    pub(crate) enabled: bool,
}

/// A run a project repeats.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Schedule)]
pub(crate) struct ScheduleView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) provider_id: String,
    pub(crate) capability: String,
    #[schema(schema_with = form_values)]
    pub(crate) input: Map<String, Value>,
    #[schema(minimum = 15, maximum = 525_600)]
    pub(crate) interval_minutes: i32,
    /// When it runs on the clock of the project, where somebody chose that.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) at: Option<ScheduleTime>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) next_run_at: OffsetDateTime,
    pub(crate) enabled: bool,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
}

impl From<schedule::Model> for ScheduleView {
    fn from(row: schedule::Model) -> Self {
        let at = ChosenTime::of(&row).map(Into::into);
        Self {
            id: row.id,
            project_id: row.project_id,
            provider_id: row.provider_id,
            capability: row.capability,
            input: object_of(&row.input),
            interval_minutes: row.interval_minutes,
            at,
            next_run_at: row.next_run_at,
            enabled: row.enabled,
            created_at: row.created_at,
        }
    }
}

/// What a check of the watchlist follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = WatchKind)]
pub(crate) enum WatchKind {
    Keyword,
    Prompt,
    Page,
    Domain,
    Custom,
}

impl WatchKind {
    /// The name it is stored under.
    pub(crate) const fn stored(self) -> &'static str {
        match self {
            Self::Keyword => "keyword",
            Self::Prompt => "prompt",
            Self::Page => "page",
            Self::Domain => "domain",
            Self::Custom => "custom",
        }
    }

    fn read(stored: &str) -> Self {
        match stored {
            "keyword" => Self::Keyword,
            "prompt" => Self::Prompt,
            "page" => Self::Page,
            "domain" => Self::Domain,
            _ => Self::Custom,
        }
    }
}

/// A check to keep: its name, what it follows, and the run that measures it.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = WatchRequest)]
pub(crate) struct WatchRequest {
    #[schema(min_length = 1, max_length = 160, extensions(("x-trim" = json!(true))))]
    pub(crate) name: String,
    pub(crate) kind: WatchKind,
    #[schema(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    pub(crate) provider_id: String,
    #[schema(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    pub(crate) capability: String,
    #[schema(schema_with = form_values)]
    pub(crate) input: Map<String, Value>,
}

/// A check of the watchlist.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = WatchItem)]
pub(crate) struct WatchItemView {
    /// The run whose finding it was saved from.
    pub(crate) source_run_id: Option<Uuid>,
    /// The place of that finding in the run.
    #[schema(minimum = 0)]
    pub(crate) source_observation: Option<i32>,
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) name: String,
    pub(crate) kind: WatchKind,
    pub(crate) provider_id: String,
    pub(crate) capability: String,
    #[schema(schema_with = form_values)]
    pub(crate) input: Map<String, Value>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
}

impl From<watch::Model> for WatchItemView {
    fn from(row: watch::Model) -> Self {
        Self {
            source_run_id: row.source_run_id,
            source_observation: row.source_observation,
            id: row.id,
            project_id: row.project_id,
            name: row.name,
            kind: WatchKind::read(&row.kind),
            provider_id: row.provider_id,
            capability: row.capability,
            input: object_of(&row.input),
            created_at: row.created_at,
        }
    }
}

/// Where the work of an action stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ActionStatus)]
pub(crate) enum ActionStatus {
    Open,
    InProgress,
    Implemented,
    Verified,
    Dismissed,
}

impl ActionStatus {
    /// The name it is stored under.
    pub(crate) const fn stored(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::Implemented => "implemented",
            Self::Verified => "verified",
            Self::Dismissed => "dismissed",
        }
    }

    fn read(stored: &str) -> Self {
        match stored {
            "in_progress" => Self::InProgress,
            "implemented" => Self::Implemented,
            "verified" => Self::Verified,
            "dismissed" => Self::Dismissed,
            _ => Self::Open,
        }
    }
}

/// How urgent an action is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ActionPriority)]
pub(crate) enum ActionPriority {
    High,
    Medium,
    Low,
}

impl ActionPriority {
    /// The name it is stored under.
    pub(crate) const fn stored(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }

    fn read(stored: &str) -> Self {
        match stored {
            "high" => Self::High,
            "low" => Self::Low,
            _ => Self::Medium,
        }
    }
}

/// A member that is given with a value when it is there: null is refused.
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(read: D) -> Result<Option<T>, D::Error> {
    T::deserialize(read).map(Some)
}

/// A member that may be left out, given, or given as null.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    read: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(read).map(Some)
}

/// What a person decided about an action. A member left out stays as it is, and null clears it.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ActionPatch, min_properties = 1)]
pub(crate) struct ActionPatch {
    #[serde(default, deserialize_with = "given")]
    #[schema(nullable = false)]
    pub(crate) status: Option<ActionStatus>,
    #[serde(default, deserialize_with = "given")]
    #[schema(nullable = false)]
    pub(crate) priority: Option<ActionPriority>,
    /// Who does the work. Null clears it.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, min_length = 1, max_length = 160)]
    pub(crate) owner: Option<Option<String>>,
    /// Where the work is followed, such as the address of an issue. Null clears it.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, min_length = 1, max_length = 1024)]
    pub(crate) external_ref: Option<Option<String>>,
    /// The later completed run that shows the work. Null clears it.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    pub(crate) verification_run_id: Option<Option<Uuid>>,
}

impl From<ActionPatch> for Change {
    fn from(patch: ActionPatch) -> Self {
        Self {
            status: patch.status.map(ActionStatus::stored),
            priority: patch.priority.map(ActionPriority::stored),
            owner: patch.owner,
            external_ref: patch.external_ref,
            verification: patch.verification_run_id,
        }
    }
}

/// What a completed run advised to do, and what a person decided about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Action)]
pub(crate) struct ActionView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    /// The run that advised it.
    pub(crate) run_id: Uuid,
    /// The place of the advice in the run.
    #[schema(minimum = 0)]
    pub(crate) ordinal: i32,
    pub(crate) title: String,
    pub(crate) reason: String,
    /// The places of the findings of the run that show it.
    pub(crate) evidence: Vec<u64>,
    pub(crate) status: ActionStatus,
    pub(crate) priority: ActionPriority,
    #[schema(required = true)]
    pub(crate) owner: Option<String>,
    #[schema(required = true)]
    pub(crate) external_ref: Option<String>,
    /// The later run that shows the work.
    #[schema(required = true)]
    pub(crate) verification_run_id: Option<Uuid>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) updated_at: OffsetDateTime,
}

impl From<action::Model> for ActionView {
    fn from(row: action::Model) -> Self {
        let places = row.evidence.as_array().map(Vec::as_slice);
        let places = places.unwrap_or_default().iter();
        Self {
            id: row.id,
            project_id: row.project_id,
            run_id: row.run_id,
            ordinal: row.ordinal,
            title: row.title,
            reason: row.reason,
            evidence: places.filter_map(Value::as_u64).collect(),
            status: ActionStatus::read(&row.status),
            priority: ActionPriority::read(&row.priority),
            owner: row.owner,
            external_ref: row.external_ref,
            verification_run_id: row.verification_run_id,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// A supplier that can follow the rank of a keyword where it was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = RankWatchProvider)]
pub(crate) struct RankSupplierView {
    pub(crate) id: String,
    pub(crate) name: String,
    /// The devices a person chooses from. Empty when the supplier asks for none.
    pub(crate) devices: Vec<String>,
    /// Whether the supplier takes the country of the keyword.
    pub(crate) country_input: bool,
}

/// A keyword a run found, with the suppliers that can follow its rank there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = RankWatchDraft)]
pub(crate) struct RankWatchDraft {
    pub(crate) keyword: String,
    pub(crate) market: String,
    pub(crate) language: String,
    #[schema(required = true)]
    pub(crate) location_code: Option<i64>,
    pub(crate) providers: Vec<RankSupplierView>,
}

/// The supplier and the device chosen to follow a keyword.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = RankWatchRequest)]
pub(crate) struct RankWatchRequest {
    #[schema(min_length = 1, max_length = 96)]
    pub(crate) provider_id: String,
    /// Required when the provider offers device options.
    #[schema(min_length = 1, max_length = 80, nullable = false)]
    pub(crate) device: Option<String>,
}
