// SPDX-License-Identifier: Apache-2.0
//! The reports kept with the code: every judge version measured on the labelled set, with the day it was measured. The
//! module writes them into its table of reports, and its settings page shows the one of the judge that rules.

use time::Date;
use time::macros::date;

use crate::score::Report;

/// A report of `tests/judge-set/visibility/reports/`, with the day it was measured.
struct Written {
    measured_on: Date,
    text: &'static str,
}

/// Every kept report. A new report adds its line here; the gate refuses a report file left out.
const WRITTEN: [Written; 1] = [Written {
    measured_on: date!(2026 - 12 - 22),
    text: include_str!("../../../../tests/judge-set/visibility/reports/names-1.json"),
}];

/// A kept report and the day it was measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// The report.
    pub report: Report,
    /// The day it was measured.
    pub measured_on: Date,
}

/// The kept reports that read; the gate proves they all do.
#[must_use]
pub fn kept() -> Vec<Kept> {
    WRITTEN
        .iter()
        .filter_map(|written| {
            let report = serde_json::from_str(written.text).ok()?;
            Some(Kept {
                report,
                measured_on: written.measured_on,
            })
        })
        .collect()
}
