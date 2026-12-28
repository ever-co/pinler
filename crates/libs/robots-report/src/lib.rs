// SPDX-License-Identifier: Apache-2.0
//! The robots file as the person who writes it needs it: its groups, its mistakes with their lines, and which crawler
//! may fetch which path.
//!
//! Reading and matching follow RFC 9309 and the longest-rule-first order the large search crawlers publish. The free
//! page checks obey a site by the same rules. The crawler of the audits has a reader of its own (`crates/libs/crawler`).
//! The cases in `tests/golden/public-tools` hold what the old functions answered.
//!
//! - [`report`](report()): a file read and tested in one call.
//! - [`parse`], [`verdict`] and [`matrix`]: the steps of it.
//! - [`generate`](generate()) and [`TEMPLATES`]: a file written from a form.

mod decide;
mod generate;
mod parse;
mod paths;
mod report;

pub use decide::{Verdict, verdict};
pub use generate::{GroupPlan, TEMPLATES, Template, generate};
pub use parse::{Group, Issue, Parsed, Rule, RuleType, Severity, SitemapLine, parse};
pub use report::{CrawlerResult, DEFAULT_CRAWLERS, MatrixRow, Report, TooMuchWork, matrix, report};
