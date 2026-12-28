// SPDX-License-Identifier: Apache-2.0
//! What answers cited: sites, buckets of a question, pages.
//!
//! Every figure counts the first capture of an answer only: of equal answers stored twice, the one of the oldest run.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::RunId;

/// The days of answers that cited sites are counted over, up to now.
pub const CITATION_WINDOW_DAYS: u32 = 90;

/// The most days of cited pages.
pub const LONGEST_CITED_PAGE_DAYS: u32 = 365;

/// The most cited pages one page of the list holds.
pub const LARGEST_CITED_PAGE_LIST: u32 = 500;

/// The most questions a cited page names.
pub const QUESTIONS_PER_PAGE: usize = 10;

/// What a person reads when the days of cited pages are out of range.
pub const WRONG_CITED_PAGE_DAYS: &str = "Give days as a whole number from 1 to 365.";

/// Where the first capture of an answer to a question falls, by what its run tells of the sources.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Bucket {
    /// A complete source list cited a competitor and no own page.
    CompetingNoOwned,
    /// An own page was cited.
    OwnedCited,
    /// Other sources were cited, neither own nor a competitor's.
    OtherSources,
    /// The source list was complete and empty.
    EmptyList,
    /// The supplier gave part of the source list.
    PartialList,
    /// The supplier gave no source list.
    MissingList,
    /// The sources cannot be tied to the answer.
    Unattributed,
    /// The engine returned no answer.
    NoAnswer,
}

impl Bucket {
    /// Every bucket, in the order reports show them.
    pub const ALL: [Self; 8] = [
        Self::CompetingNoOwned,
        Self::OwnedCited,
        Self::OtherSources,
        Self::EmptyList,
        Self::PartialList,
        Self::MissingList,
        Self::Unattributed,
        Self::NoAnswer,
    ];

    /// The buckets whose answers cite pages, the ones cited pages are made of.
    pub const CITING: [Self; 4] = [
        Self::OwnedCited,
        Self::CompetingNoOwned,
        Self::OtherSources,
        Self::PartialList,
    ];
}

/// A project and its domain, which a caller may read: its own, or a source of an agency report it was approved for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AnswerScope {
    /// The project.
    pub project: ProjectId,
    /// Its domain, in lower case. A page on it or below it is an own page.
    pub domain: String,
}

/// The classified answers of some projects.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ClassifiedAsked {
    /// The projects. The caller checked that it may read each of them.
    pub scopes: Vec<AnswerScope>,
    /// Only these buckets. Nothing for all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buckets: Option<Vec<Bucket>>,
}

/// The first capture of an answer to a question, with its bucket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClassifiedAnswer {
    /// The run that holds it.
    pub run: RunId,
    /// The project.
    pub project: ProjectId,
    /// The supplier.
    pub provider: String,
    /// When the run was stored, to the microsecond.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub recorded_at: OffsetDateTime,
    /// The position of the answer among the findings of the run.
    pub position: u32,
    /// The question.
    pub question: String,
    /// The engine as written, or nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Where it falls.
    pub bucket: Bucket,
    /// The position of the finding that counts own pages, when that one finding belongs to this answer alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_position: Option<u32>,
    /// For [`Bucket::CompetingNoOwned`], the position of the first competitor's link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub competing_position: Option<u32>,
    /// For [`Bucket::CompetingNoOwned`], the host of that link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub competing_host: Option<String>,
}

/// How many first captures of a project fall in a bucket. A bucket without one is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct BucketCount {
    /// The project.
    pub project: ProjectId,
    /// The bucket.
    pub bucket: Bucket,
    /// How many.
    pub count: u64,
}

/// A site that answers of the last [`CITATION_WINDOW_DAYS`] days cited.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CitedSite {
    /// The host without `www.`.
    pub site: String,
    /// How often: once per link of an answer, the hosts with and without `www.` added up.
    pub citations: u64,
}

/// Whose a cited page is.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PageOwner {
    /// One of its links was marked as the project's.
    Project,
    /// A link was marked as a competitor's, or its site is a saved competitor site or below one.
    Competitor,
    /// Anybody else.
    Other,
}

/// A page of the list of pages answers cited.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CitedPagesAsked {
    /// The project.
    pub project: ProjectId,
    /// Of answers of the last this many days, 1 to [`LONGEST_CITED_PAGE_DAYS`].
    pub days: u32,
    /// Only the pages of this owner. Nothing for all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<PageOwner>,
    /// The sites the project saved as its competitors.
    #[serde(default)]
    pub competitor_sites: Vec<String>,
    /// How many, 1 to [`LARGEST_CITED_PAGE_LIST`].
    pub limit: u32,
    /// How many of the first are left out.
    pub offset: u32,
    /// Only the page with this id. It is answered whenever it was cited, whoever it belongs to and wherever it stands on
    /// the list, so the days, the owner, the limit and the offset do not count for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
}

impl CitedPagesAsked {
    /// Refuses days out of range with the old sentence, and a limit out of range for the log.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        if !(1..=LARGEST_CITED_PAGE_LIST).contains(&self.limit) {
            let log = format!(
                "{} pages, and 1 to {LARGEST_CITED_PAGE_LIST} are answered",
                self.limit
            );
            return Err(CallError::permanent("out_of_range", log));
        }
        if (1..=LONGEST_CITED_PAGE_DAYS).contains(&self.days) {
            return Ok(Ok(()));
        }
        Ok(Err(Problem::bad_request(WRONG_CITED_PAGE_DAYS)))
    }
}

/// A page answers cited: its address without the part after `#`, with its site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CitedPage {
    /// SHA-256 hex of the address.
    pub page_id: String,
    /// The address.
    pub url: String,
    /// Its host in lower case, without `www.`.
    pub site: String,
    /// The newest title a finding gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// How often it was cited.
    pub citations: u64,
    /// For how many different questions.
    pub question_count: u64,
    /// The first [`QUESTIONS_PER_PAGE`] of them.
    pub questions: Vec<String>,
    /// The engines that cited it.
    pub engines: Vec<String>,
    /// Whose it is.
    pub owner: PageOwner,
    /// The competitor site, for a page of [`PageOwner::Competitor`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub competitor: Option<String>,
    /// When it was first cited.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub first_cited_at: OffsetDateTime,
    /// When it was last cited.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub last_cited_at: OffsetDateTime,
    /// The newest run that cited it.
    pub run: RunId,
    /// The position of that citation among the findings of the run.
    pub observation: u32,
}

/// One page of the list, ordered by questions, citations and last time, all descending, then by address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CitedPages {
    /// How many pages the whole list has.
    pub total: u64,
    /// The pages of this page.
    pub pages: Vec<CitedPage>,
}

/// The address behind the id of a cited page.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CitedPageAsked {
    /// The project.
    pub project: ProjectId,
    /// The id of the page, SHA-256 hex of its address.
    pub page_id: String,
}

/// Whether a text has the form of the id of a cited page.
#[must_use]
pub fn is_page_id(text: &str) -> bool {
    let hex = |one: char| one.is_ascii_digit() || ('a'..='f').contains(&one);
    text.len() == 64 && text.chars().all(hex)
}
