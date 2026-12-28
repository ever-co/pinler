// SPDX-License-Identifier: Apache-2.0
//! The page audits of a project, without the page text an audit captured.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_provider_api::{Observation, Recommendation};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use crate::ids::RunId;
use crate::run::RunStatus;

/// The most audits one page holds.
pub const LARGEST_AUDIT_PAGE: u32 = 50;

/// The most audits one question by id names.
pub const MAX_AUDIT_IDS: usize = 128;

/// What a person reads when a page of audits is too long.
pub const TOO_MANY_AUDITS: &str = "Audit history pages allow up to 50 entries.";

/// What a person reads when the last day comes before the first.
pub const DAYS_BACKWARDS: &str = "The end date must follow or equal the start date.";

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The days, in UTC, an audit was stored on: from the first through the last, each end open when left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AuditDays {
    /// The first day.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub from: Option<Date>,
    /// The last day.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub to: Option<Date>,
}

impl AuditDays {
    /// Refuses a last day before the first, with the old sentence.
    pub fn check(self) -> Result<(), Problem> {
        if let (Some(from), Some(to)) = (self.from, self.to)
            && to < from
        {
            return Err(Problem::bad_request(DAYS_BACKWARDS));
        }
        Ok(())
    }

    /// Whether a moment falls on these days.
    #[must_use]
    pub fn holds(self, moment: OffsetDateTime) -> bool {
        let day = moment.to_offset(time::UtcOffset::UTC).date();
        let after_first = self.from.is_none_or(|from| day >= from);
        let before_last = self.to.is_none_or(|to| day <= to);
        after_first && before_last
    }
}

/// The headers of every page audit of a project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AuditHeadersAsked {
    /// The project.
    pub project: ProjectId,
    /// Only audits of this series. Nothing for all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    /// Only audits stored on these days.
    #[serde(flatten)]
    pub days: AuditDays,
}

/// A page of the audits of a project with their findings.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AuditPageAsked {
    /// The project.
    pub project: ProjectId,
    /// Only audits stored on these days.
    #[serde(flatten)]
    pub days: AuditDays,
    /// How many, 1 to [`LARGEST_AUDIT_PAGE`].
    pub limit: u32,
    /// How many of the newest are left out.
    pub offset: u32,
}

impl AuditPageAsked {
    /// Refuses a page of no audit for the log, and one too long or days backwards with the old sentences.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        if self.limit == 0 {
            return Err(CallError::permanent("out_of_range", "a page of no audit"));
        }
        if self.limit > LARGEST_AUDIT_PAGE {
            return Ok(Err(Problem::bad_request(TOO_MANY_AUDITS)));
        }
        Ok(self.days.check())
    }
}

/// Some audits of a project by id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AuditEvidenceAsked {
    /// The project.
    pub project: ProjectId,
    /// The runs, at most [`MAX_AUDIT_IDS`].
    pub runs: Vec<RunId>,
}

impl AuditEvidenceAsked {
    /// Refuses more than [`MAX_AUDIT_IDS`] ids, for the log.
    pub fn check(&self) -> Answer<()> {
        if self.runs.len() <= MAX_AUDIT_IDS {
            return Ok(());
        }
        let log = format!(
            "{} audits, and at most {MAX_AUDIT_IDS} are answered",
            self.runs.len()
        );
        Err(CallError::permanent("too_many", log))
    }
}

/// What a page audit was asked to read, from the values of its form.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AuditScope {
    /// It audited page text given to it, not a page read from the web.
    pub snapshot: bool,
    /// The address it started from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// How it found further pages, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discovery: Option<String>,
    /// The sitemap it read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sitemap_url: Option<String>,
    /// The most pages it was asked to read, as written: a number or a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_limit: Option<String>,
}

/// A page audit in any state, without its findings.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AuditHeader {
    /// The run.
    pub run: RunId,
    /// When it was stored, to the microsecond.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
    /// When it ended.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub completed_at: Option<OffsetDateTime>,
    /// Its series.
    pub series: String,
    /// Where it stands.
    pub status: RunStatus,
    /// What it was asked to read.
    pub scope: AuditScope,
    /// Every value of its scope had the type the form gives it, so two audits can be compared by them.
    pub valid_types: bool,
}

/// A page audit with what it found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditEvidence {
    /// The audit.
    #[serde(flatten)]
    pub header: AuditHeader,
    /// What it found, in order.
    pub observations: Vec<Observation>,
    /// What to do about it.
    pub recommendations: Vec<Recommendation>,
}

/// A page of audits, the newest first, then by id descending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditPage {
    /// The audits.
    pub audits: Vec<AuditEvidence>,
    /// More audits follow this page.
    pub has_more: bool,
}
