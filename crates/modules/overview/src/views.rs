// SPDX-License-Identifier: Apache-2.0
//! What the two operations answer.

use ever_pinler_research_data_api::RankCounts;
use ever_pinler_site_data_api::figures::SearchMeasures;
use ever_pinler_visibility_api::{AnswersNaming, NamedCompanies, NamedCompany};
use serde::Serialize;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The measurements of a period: sums, and the average of the positions. Nothing where nobody measured, which is not 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OverviewTotals)]
pub(crate) struct Totals {
    /// Clicks from search.
    #[schema(required = true)]
    pub(crate) clicks: Option<i64>,
    /// How often the site was shown in search.
    #[schema(required = true)]
    pub(crate) impressions: Option<i64>,
    /// The average position in search, weighted by impressions, 1 at the top.
    #[schema(required = true)]
    pub(crate) average_position: Option<f64>,
    /// The answers that name the brand of the project.
    #[schema(required = true)]
    pub(crate) mentions: Option<u32>,
}

impl Totals {
    /// From what the search data of a time says, and its answers.
    pub(crate) fn of(search: Option<SearchMeasures>, answers: Option<AnswersNaming>) -> Self {
        Self {
            clicks: search.map(|one| one.clicks),
            impressions: search.map(|one| one.impressions),
            average_position: search.and_then(|one| one.position),
            mentions: answers.map(|one| one.named),
        }
    }
}

/// The measurements of a day. Search data belongs to the days its source counts; answers are counted in the days of the
/// time zone of the overview.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OverviewDay)]
pub(crate) struct Day {
    /// The day.
    #[serde(with = "day")]
    pub(crate) date: Date,
    /// Clicks from search.
    #[schema(required = true)]
    pub(crate) clicks: Option<i64>,
    /// How often the site was shown in search.
    #[schema(required = true)]
    pub(crate) impressions: Option<i64>,
    /// The average position in search, 1 at the top.
    #[schema(required = true)]
    pub(crate) average_position: Option<f64>,
    /// The answers that name the brand of the project.
    #[schema(required = true)]
    pub(crate) mentions: Option<u32>,
}

impl Day {
    /// Nothing for a day nobody measured.
    pub(crate) fn of(date: Date, totals: Totals) -> Option<Self> {
        (totals != Totals::default()).then_some(Self {
            date,
            clicks: totals.clicks,
            impressions: totals.impressions,
            average_position: totals.average_position,
            mentions: totals.mentions,
        })
    }
}

/// How many tracked keywords stood in each group of positions on a day. A keyword is in one group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OverviewPositions)]
pub(crate) struct Positions {
    /// The day, in the time zone of the overview.
    #[serde(with = "day")]
    pub(crate) date: Date,
    /// Positions 1 to 3.
    pub(crate) top3: u32,
    /// Positions 4 to 10.
    pub(crate) top10: u32,
    /// Positions 11 to 20.
    pub(crate) top20: u32,
    /// Positions 21 to 50.
    pub(crate) top50: u32,
    /// Positions 51 to 100.
    pub(crate) top100: u32,
    /// Looked for and not found.
    pub(crate) not_found: u32,
}

impl Positions {
    pub(crate) const fn of(date: Date, counts: RankCounts) -> Self {
        Self {
            date,
            top3: counts.top3,
            top10: counts.top10,
            top20: counts.top20,
            top50: counts.top50,
            top100: counts.top100,
            not_found: counts.not_found,
        }
    }
}

/// A company the answers name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OverviewAnswerShare)]
pub(crate) struct AnswerShare {
    /// Its name.
    pub(crate) name: String,
    /// The host of its site. Nothing for one that is followed by its name alone.
    #[schema(required = true)]
    pub(crate) host: Option<String>,
    /// How many answers name it.
    pub(crate) mentions: u32,
    /// It is the brand of the project.
    pub(crate) own: bool,
}

impl From<NamedCompany> for AnswerShare {
    fn from(company: NamedCompany) -> Self {
        Self {
            name: company.name,
            host: company.host,
            mentions: company.answers,
            own: company.own,
        }
    }
}

/// How a project was found over a period, day by day, beside the period before.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectOverview {
    /// The first day.
    #[serde(with = "day")]
    pub(crate) from: Date,
    /// The last day: yesterday.
    #[serde(with = "day")]
    pub(crate) to: Date,
    /// The time zone in which the days of answers and keyword positions begin and end.
    pub(crate) time_zone: String,
    /// The days something was measured on, the oldest first. A day nobody measured has no entry.
    pub(crate) days: Vec<Day>,
    /// The period.
    pub(crate) now: Totals,
    /// The same number of days just before it.
    pub(crate) before: Totals,
    /// The days of the period before.
    pub(crate) before_days: Vec<Day>,
    /// The days positions of tracked keywords were checked on, the oldest first.
    pub(crate) positions: Vec<Positions>,
    /// The companies the answers of the period name, the most named first. Nothing when there was no answer; an empty
    /// list when the answers name nobody.
    #[schema(required = true)]
    pub(crate) answers: Option<Vec<AnswerShare>>,
}

/// Who shares the answers of a period, or nothing without an answer.
pub(crate) fn shares(named: NamedCompanies) -> Option<Vec<AnswerShare>> {
    let companies = named.companies.into_iter().map(AnswerShare::from);
    (named.answers > 0).then(|| companies.collect())
}

/// The main measurements of a project over a period.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortfolioProject {
    /// The project.
    pub(crate) project_id: Uuid,
    /// What people call it.
    pub(crate) name: String,
    /// The host of its site.
    pub(crate) domain: String,
    /// The period.
    pub(crate) now: Totals,
    /// The same number of days just before it.
    pub(crate) before: Totals,
    /// The tracked keywords whose position was checked in the period. Nothing when none was.
    #[schema(required = true)]
    pub(crate) keywords: Option<u32>,
    /// Those of them in positions 1 to 10 when they were last checked in it.
    #[schema(required = true)]
    pub(crate) first_page: Option<u32>,
}

/// Every project of the workspace side by side, over a period.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Portfolio {
    /// The first day.
    #[serde(with = "day")]
    pub(crate) from: Date,
    /// The last day: yesterday.
    #[serde(with = "day")]
    pub(crate) to: Date,
    /// The time zone in which the days of answers and keyword positions begin and end.
    pub(crate) time_zone: String,
    /// The projects, the newest first.
    pub(crate) projects: Vec<PortfolioProject>,
}
