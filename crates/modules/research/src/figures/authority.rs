// SPDX-License-Identifier: Apache-2.0
//! What a backlink index says of a site: the supplier's own rank on its own scale, and how many domains link to it.
//! Two suppliers rank on their own indexes, so only readings of one supplier compare, and a rank only with another on
//! the same scale.

use ever_pinler_host_rules::bare_host;
use serde_json::Value;
use url::Url;

use super::written::is_text;
use crate::tables::{authority_reading, run};

/// The findings that come from an index of links.
const INDEX: &str = "backlink-index";

/// What a run read of one site.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reading {
    pub(crate) site: String,
    pub(crate) rank: Option<f64>,
    /// The lowest and highest rank of the supplier.
    pub(crate) scale: Option<(f64, f64)>,
    pub(crate) referring_domains: Option<f64>,
}

/// The name a supplier measures the site of a project under: its host, without `www.`. Nothing when it names none.
pub(crate) fn site_of(domain: &str) -> Option<String> {
    let address = if domain.contains("://") {
        domain.to_owned()
    } else {
        format!("https://{domain}")
    };
    let address = Url::parse(&address).ok()?;
    address.host_str().map(bare_host)
}

/// The readings of a run, one for each site it measured.
pub(crate) fn readings_of(run: &run::Model) -> Vec<Reading> {
    let findings = run.observations.as_array().map_or(&[][..], Vec::as_slice);
    let is_metric = |finding: &&Value| is_text(finding.get("kind"), "link-metric");
    let metrics: Vec<&Value> = findings.iter().filter(is_metric).collect();
    let mut readings: Vec<Reading> = Vec::new();
    for metric in &metrics {
        let Some(site) = site_in(metric) else {
            continue;
        };
        if readings.iter().all(|reading| reading.site != site) {
            readings.push(reading(&metrics, site));
        }
    }
    readings
}

/// The site a finding of an index measured.
fn site_in(finding: &Value) -> Option<&str> {
    let details = finding.get("details")?;
    let site = details.get("target")?.as_str()?;
    is_text(details.get("scope"), INDEX).then_some(site)
}

fn reading(metrics: &[&Value], site: &str) -> Reading {
    let find = |name: &str| {
        metrics.iter().find(|metric| {
            let details = metric.get("details").unwrap_or(&Value::Null);
            is_text(details.get("target"), site) && is_text(details.get("metric"), name)
        })
    };
    let number = |metric: &&Value| metric.get("value")?.as_f64();
    let rank = find("rank");
    let scale = rank.and_then(|rank| scale_of(rank));
    // A rank says nothing without its scale.
    let rank = scale.and_then(|_| rank.and_then(number));
    Reading {
        site: site.to_owned(),
        rank,
        scale: rank.and(scale),
        referring_domains: find("referring_domains").and_then(number),
    }
}

fn scale_of(metric: &Value) -> Option<(f64, f64)> {
    match metric.get("details")?.get("scale")?.as_array()?.as_slice() {
        [lowest, highest] => Some((lowest.as_f64()?, highest.as_f64()?)),
        _ => None,
    }
}

/// How a reading differs from the one before it. Nothing where either says nothing, or for ranks on two scales.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Change {
    pub(crate) rank: Option<f64>,
    pub(crate) referring_domains: Option<f64>,
}

impl Change {
    pub(crate) fn between(
        latest: &authority_reading::Model,
        previous: &authority_reading::Model,
    ) -> Self {
        let less = |one: Option<f64>, other: Option<f64>| Some(one? - other?);
        let scale = |reading: &authority_reading::Model| reading.scale_low.zip(reading.scale_high);
        let is_same_scale = scale(latest).is_some() && scale(latest) == scale(previous);
        Self {
            rank: less(latest.rank, previous.rank).filter(|_| is_same_scale),
            referring_domains: less(latest.referring_domains, previous.referring_domains),
        }
    }
}
