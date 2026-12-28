// SPDX-License-Identifier: Apache-2.0
//! Measurements in the text format a metrics server reads.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use prometheus_client::encoding::text::encode;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::histogram::Histogram;
use prometheus_client::metrics::info::Info;
use prometheus_client::registry::Registry;

use crate::{Label, Metrics};

/// The media type of the text.
pub const PROMETHEUS_MEDIA_TYPE: &str =
    "application/openmetrics-text; version=1.0.0; charset=utf-8";

/// Seconds. From an answer out of memory to the longest call the server waits for.
const BUCKETS: [f64; 12] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 10.0, 30.0, 90.0,
];

type Labels = Vec<(&'static str, String)>;
type Counters = Family<Labels, Counter>;
type Timings = Family<Labels, Histogram, fn() -> Histogram>;

/// Keeps measurements until somebody reads them. Every server has its own.
pub struct Prometheus {
    kept: Mutex<Kept>,
}

struct Kept {
    registry: Registry,
    counters: HashMap<&'static str, Counters>,
    timings: HashMap<&'static str, Timings>,
}

impl Prometheus {
    /// With the version of the program as its first entry.
    #[must_use]
    pub fn new(version: &'static str) -> Self {
        let mut registry = Registry::default();
        registry.register(
            "pinler_build",
            "The running version",
            Info::new([("version", version)]),
        );
        Self {
            kept: Mutex::new(Kept {
                registry,
                counters: HashMap::new(),
                timings: HashMap::new(),
            }),
        }
    }

    /// An answered request. `operation` is the id of the operation, or what stood in for it.
    pub fn request(&self, operation: &str, method: &str, status: u16, took: Duration) {
        let labels = vec![
            ("operation", operation.to_owned()),
            ("method", method.to_owned()),
            ("status", status.to_string()),
        ];
        self.observe("pinler_http_request_seconds", &labels, took);
    }

    /// Everything measured so far.
    pub fn text(&self) -> Result<String, std::fmt::Error> {
        let mut text = String::new();
        encode(&mut text, &self.kept().registry)?;
        Ok(text)
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn observe(&self, name: &'static str, labels: &Labels, took: Duration) {
        let kept = &mut *self.kept();
        let family = kept.timings.entry(name).or_insert_with(|| {
            let family = Timings::new_with_constructor(|| Histogram::new(BUCKETS));
            kept.registry
                .register(name, "How long it took", family.clone());
            family
        });
        family.get_or_create(labels).observe(took.as_secs_f64());
    }
}

impl std::fmt::Debug for Prometheus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Prometheus")
    }
}

impl Metrics for Prometheus {
    fn count(&self, name: &'static str, labels: &[Label], by: u64) {
        let kept = &mut *self.kept();
        let family = kept.counters.entry(name).or_insert_with(|| {
            let family = Counters::default();
            kept.registry
                .register(name, "How often it happened", family.clone());
            family
        });
        family.get_or_create(&owned(labels)).inc_by(by);
    }

    fn time(&self, name: &'static str, labels: &[Label], took: Duration) {
        self.observe(name, &owned(labels), took);
    }
}

fn owned(labels: &[Label]) -> Labels {
    labels
        .iter()
        .map(|(name, value)| (*name, (*value).to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_measured_can_be_read() {
        let metrics = Prometheus::new("1.2.3");
        metrics.count("pinler_jobs", &[("state", "done")], 2);
        metrics.count("pinler_jobs", &[("state", "done")], 1);
        metrics.time("pinler_fetch_seconds", &[], Duration::from_millis(20));
        metrics.request("listWords", "GET", 200, Duration::from_millis(3));
        let text = metrics.text().expect("a text");
        for line in [
            "pinler_build_info{version=\"1.2.3\"} 1",
            "pinler_jobs_total{state=\"done\"} 3",
            "pinler_fetch_seconds_count 1",
            "pinler_http_request_seconds_count{operation=\"listWords\",method=\"GET\",status=\"200\"} 1",
        ] {
            assert!(text.contains(line), "{line} in\n{text}");
        }
    }

    #[test]
    fn two_servers_in_one_process_count_for_themselves() {
        let (one, other) = (Prometheus::new("1.0.0"), Prometheus::new("1.0.0"));
        one.count("pinler_starts", &[], 1);
        assert!(one.text().expect("a text").contains("pinler_starts"));
        assert!(!other.text().expect("a text").contains("pinler_starts"));
    }
}
