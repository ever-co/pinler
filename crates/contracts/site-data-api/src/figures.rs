// SPDX-License-Identifier: Apache-2.0
//! `site-data.figures@1`: what other modules ask the module `site-data` of a project's own search and visit data.
//!
//! The toolbox answers its tools for the customer's own data with it, content reads the clicks of its pages, and
//! reports and alerts read the summary. Every answer says which days it covers, so a caller never shows a figure
//! without its range.

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

/// The longest range one question may cover, in days: the sixteen months a search engine keeps, and some more.
pub const LONGEST_RANGE: u32 = 500;

/// The most rows one answer holds.
pub const MOST_ROWS: u32 = 1_000;

/// The most pages one question names.
pub const MOST_PAGES: usize = 100;

/// The most projects one question about spans names.
pub const MOST_PROJECTS: usize = 200;

/// What a person reads when a range ends before it starts or is too long.
pub const WRONG_RANGE: &str = "Choose a range of 1 to 500 days that ends after it starts.";

/// What a person reads when a question asks for no row or too many.
pub const WRONG_LIMIT: &str = "Ask for 1 to 1,000 rows.";

/// What a person reads when a question names no page or too many.
pub const WRONG_PAGES: &str = "Ask about 1 to 100 addresses.";

/// What a person reads when a question names no project or too many, or when its spans do not follow each other.
pub const WRONG_SPANS: &str = "Ask about 1 to 200 projects, in spans of days that follow each other and hold at most 500 days.";

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The days of a question, both ends included, in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct DayRange {
    /// The first day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub from: Date,
    /// The last day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub to: Date,
}

impl DayRange {
    /// The days from one to the other.
    #[must_use]
    pub const fn new(from: Date, to: Date) -> Self {
        Self { from, to }
    }

    /// How many days it covers.
    #[must_use]
    pub fn days(&self) -> i64 {
        (self.to - self.from).whole_days() + 1
    }

    /// Refuses a range that ends before it starts or is longer than [`LONGEST_RANGE`].
    pub fn check(&self) -> Result<(), Problem> {
        if (1..=i64::from(LONGEST_RANGE)).contains(&self.days()) {
            return Ok(());
        }
        Err(Problem::bad_request(WRONG_RANGE))
    }
}

/// Refuses a range out of bounds, where one is given.
pub fn check_range(range: Option<&DayRange>) -> Result<(), Problem> {
    range.map_or(Ok(()), DayRange::check)
}

/// Refuses a number of rows out of bounds.
pub fn check_limit(limit: u32) -> Result<(), Problem> {
    if (1..=MOST_ROWS).contains(&limit) {
        return Ok(());
    }
    Err(Problem::bad_request(WRONG_LIMIT))
}

/// What the search rows are grouped by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SearchGroup {
    /// One row a day, `YYYY-MM-DD`.
    Day,
    /// The query.
    Query,
    /// The full address of the page.
    Page,
    /// The country as the source gives it.
    Country,
    /// `desktop`, `mobile`, `tablet` or `unknown`.
    Device,
    /// `web`, `image`, `video`, `news` or `discover`.
    SearchType,
}

/// Which search rows count. Every part left out counts every row.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct SearchFilter {
    /// Queries that hold this text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Pages whose address starts with this text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// One country as the source gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// One device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// One search type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_type: Option<String>,
    /// The search engine of the source, such as `google` or `bing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Only the queries that name the brand, or only the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<bool>,
}

/// The search rows of a project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct SearchRowsAsked {
    /// The project.
    pub project: ProjectId,
    /// The days. Left out: the last 28 days the sources will not change any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<DayRange>,
    /// Which rows count.
    #[serde(default)]
    pub filter: SearchFilter,
    /// What the rows are grouped by.
    pub group: SearchGroup,
    /// The most rows, 1 to [`MOST_ROWS`]; the most clicks first.
    pub limit: u32,
}

/// The four search measures of some rows.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchMeasures {
    /// Clicks.
    pub clicks: i64,
    /// Impressions.
    pub impressions: i64,
    /// Clicks out of impressions, from 0 to 1. Nothing without impressions.
    pub click_rate: Option<f64>,
    /// The average position, 1 at the top. Nothing without impressions.
    pub position: Option<f64>,
}

impl SearchMeasures {
    /// Nothing seen.
    pub const NONE: Self = Self {
        clicks: 0,
        impressions: 0,
        click_rate: None,
        position: None,
    };

    /// What does not hold of these measures, for the message of a failure.
    #[must_use]
    pub fn problems(&self) -> Vec<&'static str> {
        let mut problems = Vec::new();
        if self.clicks < 0 || self.impressions < 0 {
            problems.push("a count below zero");
        }
        if self.clicks > self.impressions {
            problems.push("more clicks than impressions");
        }
        let shown = self.impressions > 0;
        if shown != self.click_rate.is_some() || shown != self.position.is_some() {
            problems.push("a rate or a position without impressions, or none with them");
        }
        if self
            .click_rate
            .is_some_and(|rate| !(0.0..=1.0).contains(&rate))
        {
            problems.push("a click rate outside 0 to 1");
        }
        if self.position.is_some_and(|position| position < 1.0) {
            problems.push("a position above the first");
        }
        problems
    }
}

/// One group of search rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchRow {
    /// The value of the group.
    pub key: String,
    /// Its measures.
    pub measures: SearchMeasures,
}

/// What is known of the days of a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct DaysKnown {
    /// Days in the range.
    pub days: u32,
    /// Days no source has given yet.
    pub not_read: u32,
    /// Days a source gave only in part, such as the top queries.
    pub cut: u32,
}

/// The search rows of a project for a question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchRows {
    /// The days they cover.
    pub range: DayRange,
    /// The sources whose rows count, by plugin.
    pub sources: Vec<String>,
    /// The measures of every row that counts, also those past the limit.
    pub totals: SearchMeasures,
    /// The groups, the most clicks first.
    pub rows: Vec<SearchRow>,
    /// How many groups there are in all.
    pub total_rows: u64,
    /// What is known of the days.
    pub days: DaysKnown,
}

/// What the visits are grouped by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VisitGroup {
    /// One row a day, `YYYY-MM-DD`.
    Day,
    /// The landing page.
    Page,
    /// `organic_search`, `answer_engine`, `paid_search`, `referral`, `social`, `email`, `direct` or `other`.
    Channel,
    /// Where the visit came from, as the source names it.
    Source,
}

/// The visits of a project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct VisitRowsAsked {
    /// The project.
    pub project: ProjectId,
    /// The days. Left out: the last 28 days the sources will not change any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<DayRange>,
    /// Landing pages whose address starts with this text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// One channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// What the rows are grouped by.
    pub group: VisitGroup,
    /// The most rows, 1 to [`MOST_ROWS`]; the most sessions first.
    pub limit: u32,
}

/// An amount of one currency.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Money {
    /// Millionths of the currency.
    pub micros: i64,
    /// The currency, such as `EUR`.
    pub currency: String,
}

/// The visit measures of some rows. A measure no connected source gives is nothing, never 0.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct VisitMeasures {
    /// Sessions.
    pub sessions: Option<i64>,
    /// People.
    pub users: Option<i64>,
    /// Key events, such as a sign-up.
    pub key_events: Option<i64>,
    /// Revenue, each currency apart.
    pub revenue: Option<Vec<Money>>,
}

/// One group of visits.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct VisitRow {
    /// The value of the group.
    pub key: String,
    /// Its measures.
    pub measures: VisitMeasures,
}

/// The visits of a project for a question.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct VisitRows {
    /// The days they cover.
    pub range: DayRange,
    /// The sources whose visits count, by plugin.
    pub sources: Vec<String>,
    /// The measures of every visit that counts.
    pub totals: VisitMeasures,
    /// The groups, the most sessions first.
    pub rows: Vec<VisitRow>,
    /// How many groups there are in all.
    pub total_rows: u64,
}

/// Pages of a project to ask the index about.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PagesAsked {
    /// The project.
    pub project: ProjectId,
    /// 1 to [`MOST_PAGES`] full addresses on the project's site.
    pub pages: Vec<String>,
}

impl PagesAsked {
    /// Refuses no page or too many.
    pub fn check(&self) -> Result<(), Problem> {
        if (1..=MOST_PAGES).contains(&self.pages.len()) {
            return Ok(());
        }
        Err(Problem::bad_request(WRONG_PAGES))
    }
}

/// What the last check of a page found in the index of the search engine of the project's index source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IndexStanding {
    /// Never checked.
    NotChecked,
    /// In the index.
    Indexed,
    /// Not in the index.
    NotIndexed,
    /// The source would not say.
    Failed,
}

/// What the index knows of a page.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PageIndex {
    /// The page, as it was asked.
    pub page: String,
    /// What its last check found.
    pub standing: IndexStanding,
    /// A new check of it waits.
    pub waits: bool,
    /// The verdict in the source's words, such as `PASS`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<String>,
    /// What the source says about its coverage, in its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<String>,
    /// Why the source would not say, or that the page left the index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When the search engine read it last.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub last_crawl_at: Option<OffsetDateTime>,
    /// When it was checked last.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub checked_at: Option<OffsetDateTime>,
}

impl PageIndex {
    /// A page never checked and not waiting for a check.
    #[must_use]
    pub const fn not_checked(page: String) -> Self {
        Self {
            page,
            standing: IndexStanding::NotChecked,
            waits: false,
            verdict: None,
            coverage: None,
            reason: None,
            last_crawl_at: None,
            checked_at: None,
        }
    }
}

/// The clicks of the pages under an address.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PageClicksAsked {
    /// The project.
    pub project: ProjectId,
    /// The days. Left out: the last 28 days the sources will not change any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<DayRange>,
    /// Pages whose address starts with this, such as `https://example.com/blog/`.
    pub prefix: String,
}

/// The clicks and impressions of one page.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PageClick {
    /// The full address.
    pub page: String,
    /// Clicks.
    pub clicks: i64,
    /// Impressions.
    pub impressions: i64,
}

/// The pages under an address, the most clicks first.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PageClicks {
    /// The days they cover.
    pub range: DayRange,
    /// At most [`MOST_ROWS`] pages.
    pub pages: Vec<PageClick>,
    /// False when there are more pages, or when a source gave some days only in part.
    pub complete: bool,
}

/// The summary of a project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct SummaryAsked {
    /// The project.
    pub project: ProjectId,
    /// The days. Left out: the last 28 days the sources will not change any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<DayRange>,
}

/// The four search measures and the visits of a range, beside those of the days just before it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Summary {
    /// The days.
    pub range: DayRange,
    /// As many days just before them.
    pub before: DayRange,
    /// The search measures of the range and of the days before. Nothing while no source gives search rows.
    pub search: Option<[SearchMeasures; 2]>,
    /// The visits of the range and of the days before. Nothing while no source gives visits.
    pub visits: Option<[VisitMeasures; 2]>,
}

/// The search measures of several projects, each summed over the same spans of days.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct SearchSpansAsked {
    /// 1 to [`MOST_PROJECTS`] projects.
    pub projects: Vec<ProjectId>,
    /// The spans, the oldest first. Each begins the day after the one before it ends, and together they hold at most
    /// [`LONGEST_RANGE`] days.
    pub spans: Vec<DayRange>,
}

impl SearchSpansAsked {
    /// The days from the first span to the last. Refuses no project or too many, and spans that are no spans, leave a
    /// day out, share one, or hold too many days together.
    pub fn check(&self) -> Result<DayRange, Problem> {
        let refused = || Problem::bad_request(WRONG_SPANS);
        let (first, last) = self
            .spans
            .first()
            .zip(self.spans.last())
            .ok_or_else(refused)?;
        let whole = DayRange::new(first.from, last.to);
        let follow = |pair: &[DayRange]| pair[0].to.next_day() == Some(pair[1].from);
        let in_order = self.spans.windows(2).all(follow);
        let each_holds = self.spans.iter().all(|span| span.check().is_ok());
        let few_projects = (1..=MOST_PROJECTS).contains(&self.projects.len());
        if few_projects && in_order && each_holds && whole.check().is_ok() {
            return Ok(whole);
        }
        Err(refused())
    }
}

/// The search measures of one project over the spans of a question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectSearch {
    /// The project.
    pub project: ProjectId,
    /// One for each span, in the order of the spans. Nothing for a span of which no source read a day: that is not
    /// measured, while a day read without a click is 0.
    pub spans: Vec<Option<SearchMeasures>>,
}

/// The refusal for a project that does not exist or belongs to another workspace. Nobody learns which.
#[must_use]
pub fn project_not_found() -> Problem {
    Problem::not_found("Project was not found.")
}

contract! {
    /// The customer's own search and visit data of the projects of the workspace a call is for.
    pub trait SiteDataFigures = "site-data.figures" @ 1, Service {
        /// Search rows grouped, with the totals of every row that counts.
        fn search_rows(SearchRowsAsked) -> Result<SearchRows, Problem> as "search-rows", resend Safe;
        /// Visits grouped, with the totals of every visit that counts.
        fn visit_rows(VisitRowsAsked) -> Result<VisitRows, Problem> as "visit-rows", resend Safe;
        /// What the index knows of each page, each once and in the order asked.
        fn index_states(PagesAsked) -> Result<Vec<PageIndex>, Problem> as "index-states", resend Safe;
        /// Queues a check of each page that does not wait for one and answers as `index_states` does. It uses the
        /// source's quota of the day, past which a page waits for the next day; a page that waits keeps its turn.
        fn inspect(PagesAsked) -> Result<Vec<PageIndex>, Problem> as "inspect", resend Safe;
        /// The clicks of the pages under an address.
        fn page_clicks(PageClicksAsked) -> Result<PageClicks, Problem> as "page-clicks", resend Safe;
        /// The search measures and visits of a range, beside the days before it.
        fn summary(SummaryAsked) -> Result<Summary, Problem> as "summary", resend Safe;
        /// The search measures of several projects over spans of days, for a page that shows many projects or many days.
        /// A project of another workspace, or without a source of search rows, is left out; the others come in the order
        /// asked. It costs the same for one project as for all of them.
        fn search_spans(SearchSpansAsked) -> Result<Vec<ProjectSearch>, Problem> as "search-spans", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;
    use time::macros::date;

    use super::*;

    #[test]
    fn every_question_only_reads_or_queues_a_check() {
        let operations = <dyn SiteDataFigures as Contract>::operations();
        let marks: Vec<Resend> = operations.iter().map(|one| one.resend).collect();
        assert_eq!(marks, [Resend::Safe; 7]);
        let name = <dyn SiteDataFigures as Contract>::CONTRACT.to_string();
        assert_eq!(name, "site-data.figures@1");
    }

    #[test]
    fn a_range_runs_one_to_five_hundred_days_and_a_question_one_to_a_thousand_rows() {
        let one = DayRange::new(date!(2026 - 03 - 01), date!(2026 - 03 - 01));
        assert_eq!((one.days(), one.check()), (1, Ok(())));
        let longest = DayRange::new(date!(2025 - 01 - 01), date!(2026 - 05 - 15));
        assert_eq!((longest.days(), longest.check()), (500, Ok(())));
        let longer = DayRange::new(date!(2025 - 01 - 01), date!(2026 - 05 - 16));
        let backwards = DayRange::new(date!(2026 - 03 - 02), date!(2026 - 03 - 01));
        for wrong in [longer, backwards] {
            assert_eq!(wrong.check(), Err(Problem::bad_request(WRONG_RANGE)));
        }
        assert_eq!(check_range(None), Ok(()));
        assert_eq!(check_limit(1_000), Ok(()));
        assert_eq!(check_limit(0), Err(Problem::bad_request(WRONG_LIMIT)));
        let none = PagesAsked {
            project: ProjectId::from(uuid::Uuid::nil()),
            pages: Vec::new(),
        };
        assert_eq!(none.check(), Err(Problem::bad_request(WRONG_PAGES)));
        let written = serde_json::to_value(one).expect("JSON");
        assert_eq!(written, json!({ "from": "2026-03-01", "to": "2026-03-01" }));
    }

    #[test]
    fn spans_follow_each_other_and_hold_at_most_five_hundred_days() {
        let project = ProjectId::from(uuid::Uuid::nil());
        let asked = |spans: &[(Date, Date)]| SearchSpansAsked {
            projects: vec![project],
            spans: spans
                .iter()
                .map(|(from, to)| DayRange::new(*from, *to))
                .collect(),
        };
        let (one, two, three) = (
            date!(2026 - 03 - 01),
            date!(2026 - 03 - 02),
            date!(2026 - 03 - 03),
        );
        let good = asked(&[(one, one), (two, three)]);
        assert_eq!(good.check(), Ok(DayRange::new(one, three)));
        let far = date!(2027 - 07 - 14);
        let longest = asked(&[(one, one), (two, far - time::Duration::days(1))]);
        assert_eq!(longest.check().map(|whole| whole.days()), Ok(500));
        let wrong = [
            asked(&[]),
            asked(&[(one, two), (two, three)]),
            asked(&[(one, one), (three, three)]),
            asked(&[(two, one)]),
            asked(&[(one, one), (two, far)]),
            SearchSpansAsked {
                projects: Vec::new(),
                ..good.clone()
            },
            SearchSpansAsked {
                projects: vec![project; MOST_PROJECTS + 1],
                ..good
            },
        ];
        for one in wrong {
            assert_eq!(one.check(), Err(Problem::bad_request(WRONG_SPANS)));
        }
    }

    #[test]
    fn measures_say_what_does_not_hold() {
        let seen = SearchMeasures {
            clicks: 5,
            impressions: 50,
            click_rate: Some(0.1),
            position: Some(3.2),
        };
        assert_eq!(seen.problems(), Vec::<&str>::new());
        assert_eq!(SearchMeasures::NONE.problems(), Vec::<&str>::new());
        let wrong = SearchMeasures {
            clicks: 60,
            position: Some(0.5),
            ..seen
        };
        assert_eq!(
            wrong.problems(),
            ["more clicks than impressions", "a position above the first"]
        );
        let unseen = SearchMeasures {
            impressions: 0,
            clicks: 0,
            ..seen
        };
        assert_eq!(
            unseen.problems(),
            ["a rate or a position without impressions, or none with them"]
        );
    }
}
