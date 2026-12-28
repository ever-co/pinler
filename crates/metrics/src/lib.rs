// SPDX-License-Identifier: Apache-2.0
//! Counters and timings, and the log of the server. A label has one of a few values: never an id, a name or an
//! address.

mod log;
mod prometheus;

use std::time::Duration;

pub use log::{LogError, LogFormat, start_log};
pub use prometheus::{PROMETHEUS_MEDIA_TYPE, Prometheus};

/// A label of a measurement.
pub type Label = (&'static str, &'static str);

/// Takes measurements.
pub trait Metrics: Send + Sync {
    /// Adds to a counter.
    fn count(&self, name: &'static str, labels: &[Label], by: u64);
    /// Records how long something took.
    fn time(&self, name: &'static str, labels: &[Label], took: Duration);
}

/// Takes measurements and forgets them.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMetrics;

impl Metrics for NoMetrics {
    fn count(&self, _: &'static str, _: &[Label], _: u64) {}
    fn time(&self, _: &'static str, _: &[Label], _: Duration) {}
}
