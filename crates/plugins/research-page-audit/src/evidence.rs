// SPDX-License-Identifier: Apache-2.0
//! How much an audit may read and keep, and what it keeps.

use std::time::Duration;

use ever_pinler_page_reader::Limits;
use ever_pinler_page_rule_api::MOST_FINDINGS;
use ever_pinler_research_provider_api::{Observation, Recommendation, RunResult};
use serde::Serialize;
use serde_json::Value;

use crate::coverage::{Details, details};

/// Why an audit stops when its findings are as many as one run may keep.
pub(crate) const EVIDENCE_LIMIT: &str = "The stored page evidence limit was reached.";

/// How far a live audit goes. It ends at the first of these it reaches, and the page it was at is left out as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditLimits {
    /// How long it may take.
    pub time: Duration,
    /// How many requests it may send, those of robots files, sitemaps and redirects included.
    pub requests: u32,
    /// How many bytes all answers together may have.
    pub transfer_bytes: u64,
    /// How many bytes its findings may have as JSON.
    pub evidence_bytes: usize,
    /// How many observations it may keep.
    pub observations: usize,
    /// How many recommendations it may keep.
    pub recommendations: usize,
    /// How long the page rules of one plugin may take for a page. A plugin that takes longer is not asked again.
    pub rules: Duration,
}

impl Default for AuditLimits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(90),
            requests: 125,
            transfer_bytes: 24_000_000,
            evidence_bytes: 2_000_000,
            observations: 5_000,
            recommendations: 2_000,
            rules: Duration::from_secs(10),
        }
    }
}

impl AuditLimits {
    /// The part the page reader keeps to.
    pub(crate) const fn of_the_reader(&self) -> Limits {
        Limits {
            time: self.time,
            requests: self.requests,
            bytes: self.transfer_bytes,
        }
    }

    /// The limits as the last row of an audit names them.
    pub(crate) fn told(&self) -> Details {
        details([
            ("durationMs", milliseconds(self.time)),
            ("requests", Value::from(self.requests)),
            ("transferBytes", Value::from(self.transfer_bytes)),
            ("evidenceBytes", Value::from(self.evidence_bytes)),
            ("observations", Value::from(self.observations)),
            ("recommendations", Value::from(self.recommendations)),
            ("pageFindings", Value::from(MOST_FINDINGS)),
        ])
    }
}

/// A time as a whole number of milliseconds, the half rounded up.
pub(crate) fn milliseconds(time: Duration) -> Value {
    let rounded = time + Duration::from_micros(500);
    Value::from(u64::try_from(rounded.as_millis()).unwrap_or(u64::MAX))
}

/// Lets recommendations point at the same observations when those stand behind so many others.
fn point_behind(others: usize, recommendations: &mut [Recommendation]) {
    let evidence = recommendations.iter_mut().flat_map(|one| &mut one.evidence);
    evidence.for_each(|shows| *shows += others as u64);
}

/// Adds findings of the same page behind those it has.
pub(crate) fn append(result: &mut RunResult, mut more: RunResult) {
    point_behind(result.observations.len(), &mut more.recommendations);
    result.observations.append(&mut more.observations);
    result.recommendations.append(&mut more.recommendations);
}

/// The findings of all pages so far.
#[derive(Debug, Default)]
pub(crate) struct Evidence {
    pub(crate) result: RunResult,
    /// How many bytes the pages have as JSON.
    pub(crate) bytes: usize,
}

#[derive(Serialize)]
struct Stored<'a> {
    observations: &'a [Observation],
    recommendations: &'a [Recommendation],
}

impl Evidence {
    /// Adds the findings of a page, whose recommendations point at its own observations. False: they are too many, and
    /// none was added.
    pub(crate) fn add(&mut self, mut page: RunResult, limits: &AuditLimits) -> bool {
        let before = self.result.observations.len();
        let observations = before + page.observations.len();
        let recommendations = self.result.recommendations.len() + page.recommendations.len();
        if observations > limits.observations || recommendations > limits.recommendations {
            return false;
        }
        point_behind(before, &mut page.recommendations);
        let stored = Stored {
            observations: &page.observations,
            recommendations: &page.recommendations,
        };
        let stored = serde_json::to_vec(&stored).map_or(usize::MAX, |json| json.len());
        let bytes = self.bytes.saturating_add(stored);
        if bytes > limits.evidence_bytes {
            return false;
        }
        self.bytes = bytes;
        self.result.observations.append(&mut page.observations);
        self.result
            .recommendations
            .append(&mut page.recommendations);
        true
    }
}
