// SPDX-License-Identifier: Apache-2.0
//! The answers of a project in two windows of days, side by side: all of them, and in groups that were asked the same
//! of the same engine. A difference is told only between groups that say everything about what was asked, and only from
//! answers whose outcome is known.

use std::cmp;
use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::sea_query::{
    Expr, ExprTrait as _, Func, OverStatement as _, Query, SelectStatement, SimpleExpr,
    WindowStatement,
};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, FromQueryResult, Order, QueryFilter as _, QueryOrder as _,
    QuerySelect as _, QueryTrait as _, Select,
};
use serde::Serialize;
use serde_json::Number;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::overview::first_answers;
use super::view::number;
use crate::tables::answer;

/// The place of an answer in its group, the newest first.
const PLACE: &str = "place";
const RANKED: &str = "ranked";

/// Some whole days of UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Days {
    pub(crate) from: Date,
    pub(crate) to: Date,
}

impl Days {
    fn hold(self) -> SimpleExpr {
        let measured = answer::Column::MeasuredAt;
        let after = measured.gte(self.from.midnight().assume_utc());
        // The last day there is has no day after it.
        let Some(next) = self.to.next_day() else {
            return after;
        };
        after.and(measured.lt(next.midnight().assume_utc()))
    }
}

/// A part of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Page {
    pub(crate) limit: u64,
    pub(crate) offset: u64,
}

/// What was asked, of whom and where. The groups stand in this order, by the bytes of each text, and what was not
/// stated comes first.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, FromQueryResult)]
struct Asked {
    #[sea_orm(alias = "answered_by")]
    model: Option<String>,
    engine: Option<String>,
    market: Option<String>,
    method: Option<String>,
    prompt: Option<String>,
    series: String,
    language: Option<String>,
    provider_id: String,
}

impl Asked {
    /// Whether the supplier stated everything, so two groups that agree were asked the same.
    fn is_complete(&self) -> bool {
        let stated = [
            &self.model,
            &self.engine,
            &self.market,
            &self.method,
            &self.prompt,
            &self.language,
        ];
        stated.into_iter().all(Option::is_some)
    }
}

impl From<answer::Model> for Asked {
    fn from(row: answer::Model) -> Self {
        Self {
            model: row.answered_by,
            engine: row.engine,
            market: row.market,
            method: row.method,
            prompt: row.prompt,
            series: row.series,
            language: row.language,
            provider_id: row.provider_id,
        }
    }
}

/// Answers that agree in everything that is counted.
#[derive(Debug, FromQueryResult)]
struct Alike {
    #[sea_orm(nested)]
    asked: Asked,
    #[sea_orm(nested)]
    counts: Counts,
}

/// What they agree in, how many there are, and the first and last of them.
#[derive(Debug, FromQueryResult)]
struct Counts {
    returned: bool,
    mentioned: Option<bool>,
    cited: Option<bool>,
    count: i64,
    first: OffsetDateTime,
    last: OffsetDateTime,
}

/// How often something was so, among the returned answers where it is known.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = AnswerCohortMetric)]
pub(crate) struct MetricView {
    /// Returned answers with an observed mention or project citation.
    positive: u32,
    /// Returned answers whose outcome for this metric is known.
    known: u32,
    /// Returned answers whose outcome for this metric is unknown.
    unknown: u32,
}

impl MetricView {
    fn add(&mut self, outcome: Option<bool>, count: u32) {
        let Some(is_so) = outcome else {
            self.unknown += count;
            return;
        };
        self.known += count;
        if is_so {
            self.positive += count;
        }
    }

    /// How many percentage points the share grew from this one to a later one, to the hundredth. Nothing when either has
    /// no known outcome.
    fn change_to(self, later: Self) -> Option<Number> {
        if self.known == 0 || later.known == 0 {
            return None;
        }
        let share = |metric: Self| f64::from(metric.positive) / f64::from(metric.known);
        let hundredths = (share(later) - share(self)) * 10_000.0;
        number((hundredths + 0.5).floor() / 100.0)
    }
}

/// Whose word the date of an answer is: the supplier's, or the start of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AnswerDate {
    Captured,
    Run,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum AnswerState {
    Returned,
    NoAnswer,
}

/// An answer behind a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AnswerCohortEvidence)]
pub(crate) struct EvidenceView {
    run_id: Uuid,
    #[serde(with = "ever_pinler_core::moment")]
    observed_at: OffsetDateTime,
    #[schema(inline)]
    date_source: AnswerDate,
    #[schema(inline)]
    state: AnswerState,
}

impl From<&answer::Model> for EvidenceView {
    fn from(row: &answer::Model) -> Self {
        let is_dated = row.captured_at.is_some();
        let (dated, undated) = (AnswerDate::Captured, AnswerDate::Run);
        let (answered, silent) = (AnswerState::Returned, AnswerState::NoAnswer);
        Self {
            run_id: row.run_id,
            observed_at: row.measured_at,
            date_source: if is_dated { dated } else { undated },
            state: if row.returned { answered } else { silent },
        }
    }
}

/// What some answers add up to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AnswerCohortStats)]
pub(crate) struct StatsView {
    /// Distinct measurements including explicit no-answer observations.
    samples: u32,
    returned: u32,
    no_answer: u32,
    mention: MetricView,
    citation: MetricView,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    first_sample_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    last_sample_at: Option<OffsetDateTime>,
    /// Page of samples in this group or whole window, ordered by observation time descending.
    #[schema(max_items = 20)]
    evidence: Vec<EvidenceView>,
}

impl StatsView {
    fn add(&mut self, alike: &Counts) {
        let count = u32::try_from(alike.count).unwrap_or(u32::MAX);
        self.samples += count;
        if alike.returned {
            self.returned += count;
            self.mention.add(alike.mentioned, count);
            self.citation.add(alike.cited, count);
        } else {
            self.no_answer += count;
        }
        let first = self.first_sample_at.unwrap_or(alike.first);
        self.first_sample_at = Some(cmp::min(first, alike.first));
        self.last_sample_at = cmp::max(self.last_sample_at, Some(alike.last));
    }
}

/// All answers of a window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = AnswerCohortWindow)]
pub(crate) struct WindowView {
    #[schema(value_type = String, format = Date)]
    from: String,
    #[schema(value_type = String, format = Date)]
    to: String,
    #[serde(flatten)]
    stats: StatsView,
}

/// Whether two windows of a group can be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Standing {
    /// Both windows hold answers, and what was asked is known.
    Comparable,
    /// The supplier left out a part of what was asked.
    UnknownContext,
    BaselineOnly,
    CurrentOnly,
}

/// How a group changed from the baseline to the current window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AnswerCohortComparison)]
pub(crate) struct ComparisonView {
    #[schema(inline)]
    status: Standing,
    #[schema(value_type = Option<f64>, required = true, minimum = -100, maximum = 100)]
    mention_delta_pp: Option<Number>,
    #[schema(value_type = Option<f64>, required = true, minimum = -100, maximum = 100)]
    citation_delta_pp: Option<Number>,
}

/// Answers to one question, asked the same way of the same engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AnswerCohortGroup)]
pub(crate) struct GroupView {
    provider_id: String,
    /// Measurement selector fingerprint including provider and project context.
    series: String,
    #[schema(required = true)]
    prompt: Option<String>,
    #[schema(required = true)]
    engine: Option<String>,
    #[schema(required = true)]
    method: Option<String>,
    #[schema(required = true)]
    model: Option<String>,
    #[schema(required = true)]
    market: Option<String>,
    #[schema(required = true)]
    language: Option<String>,
    baseline: StatsView,
    current: StatsView,
    comparison: ComparisonView,
}

impl GroupView {
    fn of(asked: Asked, [baseline, current]: Windows) -> Self {
        let status = standing(&asked, &baseline, &current);
        let change = |before: MetricView, after: MetricView| {
            let is_fair = status == Standing::Comparable;
            is_fair.then(|| before.change_to(after)).flatten()
        };
        Self {
            comparison: ComparisonView {
                status,
                mention_delta_pp: change(baseline.mention, current.mention),
                citation_delta_pp: change(baseline.citation, current.citation),
            },
            provider_id: asked.provider_id,
            series: asked.series,
            prompt: asked.prompt,
            engine: asked.engine,
            method: asked.method,
            model: asked.model,
            market: asked.market,
            language: asked.language,
            baseline,
            current,
        }
    }
}

/// The two windows of a project, with a page of the groups of their answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AnswerCohortReport)]
pub(crate) struct CohortsView {
    project_id: Uuid,
    baseline: WindowView,
    current: WindowView,
    total_groups: usize,
    /// Matched fully specified groups present in both periods.
    comparable_groups: usize,
    #[schema(minimum = 1, maximum = 200)]
    limit: u64,
    offset: u64,
    #[schema(minimum = 1, maximum = 20)]
    evidence_limit: u64,
    evidence_offset: u64,
    groups: Vec<GroupView>,
}

/// The baseline and the current window.
type Windows = [StatsView; 2];

fn standing(asked: &Asked, baseline: &StatsView, current: &StatsView) -> Standing {
    if !asked.is_complete() {
        return Standing::UnknownContext;
    }
    match (baseline.samples, current.samples) {
        (0, _) => Standing::CurrentOnly,
        (_, 0) => Standing::BaselineOnly,
        _ => Standing::Comparable,
    }
}

/// Which answers to set side by side: the baseline and the current window, which groups, and which answers of each.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Compared {
    pub(crate) windows: [Days; 2],
    pub(crate) groups: Page,
    pub(crate) evidence: Page,
}

/// Compares the answers of a project. The rows of its runs are there, as [`catch_up`](super::catch_up) makes them.
pub(crate) async fn compare(
    txn: &TenantTxn,
    project: Uuid,
    asked: Compared,
) -> Result<CohortsView, DbErr> {
    let Compared {
        windows,
        groups: page,
        evidence,
    } = asked;
    let mut totals = Windows::default();
    let mut groups: BTreeMap<Asked, Windows> = BTreeMap::new();
    for (place, days) in windows.into_iter().enumerate() {
        let answers = first_answers(txn, project).filter(days.hold());
        for alike in counted(txn, answers.clone()).await? {
            totals[place].add(&alike.counts);
            groups.entry(alike.asked).or_default()[place].add(&alike.counts);
        }
        let newest = newest(answers)
            .limit(evidence.limit)
            .offset(evidence.offset);
        let newest = newest.all(txn.conn()).await?;
        totals[place].evidence = newest.iter().map(EvidenceView::from).collect();
    }
    let total_groups = groups.len();
    let is_comparable = |(asked, [baseline, current]): &(&Asked, &Windows)| {
        standing(asked, baseline, current) == Standing::Comparable
    };
    let comparable_groups = groups.iter().filter(is_comparable).count();
    let offset = usize::try_from(page.offset).unwrap_or(usize::MAX);
    let limit = usize::try_from(page.limit).unwrap_or(usize::MAX);
    let mut shown: BTreeMap<Asked, Windows> = groups.into_iter().skip(offset).take(limit).collect();
    for (place, days) in windows.into_iter().enumerate() {
        let series = shown.keys().map(|asked| asked.series.clone()).collect();
        for row in newest_of_groups(txn, project, days, series, evidence).await? {
            let view = EvidenceView::from(&row);
            if let Some(group) = shown.get_mut(&row.into()) {
                group[place].evidence.push(view);
            }
        }
    }
    let [baseline, current] = totals;
    let [of_baseline, of_current] = windows;
    let window = |days: Days, stats| WindowView {
        from: days.from.to_string(),
        to: days.to.to_string(),
        stats,
    };
    let shown = shown.into_iter();
    Ok(CohortsView {
        project_id: project,
        baseline: window(of_baseline, baseline),
        current: window(of_current, current),
        total_groups,
        comparable_groups,
        limit: page.limit,
        offset: page.offset,
        evidence_limit: evidence.limit,
        evidence_offset: evidence.offset,
        groups: shown
            .map(|(asked, windows)| GroupView::of(asked, windows))
            .collect(),
    })
}

async fn counted(txn: &TenantTxn, answers: Select<answer::Entity>) -> Result<Vec<Alike>, DbErr> {
    use answer::Column as A;
    let mut asked = answers.select_only();
    for column in ASKED
        .into_iter()
        .chain([A::Returned, A::Mentioned, A::Cited])
    {
        asked = asked.column(column).group_by(column);
    }
    asked
        .column_as(A::Id.count(), "count")
        .column_as(A::MeasuredAt.min(), "first")
        .column_as(A::MeasuredAt.max(), "last")
        .into_model()
        .all(txn.conn())
        .await
}

/// The columns that say what was asked.
const ASKED: [answer::Column; 8] = [
    answer::Column::AnsweredBy,
    answer::Column::Engine,
    answer::Column::Market,
    answer::Column::Method,
    answer::Column::Prompt,
    answer::Column::Series,
    answer::Column::Language,
    answer::Column::ProviderId,
];

fn newest(answers: Select<answer::Entity>) -> Select<answer::Entity> {
    use answer::Column as A;
    answers
        .order_by_desc(A::MeasuredAt)
        .order_by_desc(A::RunId)
        .order_by_asc(A::Position)
}

/// A page of the answers of each group of these series, the newest first.
async fn newest_of_groups(
    txn: &TenantTxn,
    project: Uuid,
    days: Days,
    series: Vec<String>,
    page: Page,
) -> Result<Vec<answer::Model>, DbErr> {
    use answer::Column as A;
    let answers = first_answers(txn, project)
        .filter(days.hold())
        .filter(A::Series.is_in(series));
    let ranked = ranked(answers.select_only().column(A::Id).into_query());
    let place = || Expr::col((RANKED, PLACE));
    let last = page.offset.saturating_add(page.limit);
    let shown = Query::select()
        .column((RANKED, A::Id))
        .from_subquery(ranked, RANKED)
        .and_where(place().gt(page.offset))
        .and_where(place().lte(last))
        .to_owned();
    let shown = answer::Entity::find()
        .filter(A::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(A::Id.in_subquery(shown));
    newest(shown).all(txn.conn()).await
}

fn ranked(mut answers: SelectStatement) -> SelectStatement {
    use answer::Column as A;
    let mut window = WindowStatement::new();
    window
        .partition_by_columns(ASKED.map(|column| column.as_column_ref()))
        .order_by(A::MeasuredAt.as_column_ref(), Order::Desc)
        .order_by(A::RunId.as_column_ref(), Order::Desc)
        .order_by(A::Position.as_column_ref(), Order::Asc);
    let place = Func::cust("row_number");
    answers.expr_window_as(place, window, PLACE).to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::figures::tests::cases_of;

    fn metric(recorded: &Value) -> MetricView {
        let count = |name: &str| {
            let count = recorded[name].as_u64().expect("a count");
            u32::try_from(count).expect("a count")
        };
        MetricView {
            positive: count("positive"),
            known: count("known"),
            unknown: count("unknown"),
        }
    }

    #[test]
    fn a_share_changes_by_what_the_old_app_said() {
        let cases = cases_of("share-delta");
        assert!(cases.len() > 10);
        for case in cases {
            let [before, after] = [0, 1].map(|place| metric(&case["input"][place]));
            let change = before.change_to(after);
            assert_eq!(json!(change), case["output"], "{}", case["name"]);
        }
    }
}
