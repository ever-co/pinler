// SPDX-License-Identifier: Apache-2.0
//! What a person should know beside the figures of a report: days Google may not have finished, figures it estimated
//! from a part of the visits, and rows it left out. The old app said none of it.
//!
//! From `developers.google.com/webmaster-tools/v1/searchanalytics/query`, the `ResponseMetaData` of
//! `developers.google.com/analytics/devguides/reporting/data/v1/rest` and `support.google.com/analytics/answer/11198161`,
//! read on 2026-12-24.

use ever_pinler_research_provider_api::{Observation, Observed};
use ever_pinler_stable_json::number as written;
use ever_pinler_supplier_evidence::values::{number, object, rows};
use ever_pinler_supplier_evidence::{Details, observation};
use serde_json::{Number, Value};
use time::{Date, Duration, OffsetDateTime};

use crate::Google;
use crate::report::Period;
use crate::wire::Row;

/// Today and the two days before it. Search Console leaves out a day it has not finished, and Google Analytics may still
/// change one for 48 hours.
const OPEN_DAYS: i64 = 3;
/// How far the clocks of California are behind Greenwich, where Search Console counts its days.
const CALIFORNIA: Duration = Duration::hours(8);

/// What Google Analytics says of the figures of an answer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Remarks {
    /// The figures are estimated from a part of the visits.
    is_sampled: bool,
    /// How large that part is, in percent, when Google names both numbers.
    share: Option<f64>,
    /// Rows are missing: held back because they are about few people, or put together in one row named `(other)`.
    left_out: bool,
}

impl Remarks {
    pub(crate) fn of(answer: &Row) -> Self {
        let metadata = object(answer.get("metadata"));
        let is_true = |name: &str| metadata.get(name) == Some(&Value::Bool(true));
        let sampling = rows(metadata.get("samplingMetadatas")).next();
        let is_truncated = rows(metadata.get("dataTruncationReasons")).next().is_some();
        Self {
            is_sampled: sampling.is_some(),
            share: sampling.and_then(share_of),
            left_out: is_true("subjectToThresholding")
                || is_true("dataLossFromOtherRow")
                || is_truncated,
        }
    }

    /// Whether the figures count every visit, as far as Google says.
    pub(crate) const fn is_whole(&self) -> bool {
        !self.is_sampled && !self.left_out
    }

    /// These and those of another page of the same report.
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            is_sampled: self.is_sampled || other.is_sampled,
            share: self.share.or(other.share),
            left_out: self.left_out || other.left_out,
        }
    }

    /// One line for each remark, for the end of a run.
    pub(crate) fn lines(&self, details: &Details) -> Vec<Observation> {
        let sampled = self.is_sampled.then(|| Observation {
            value: self.share.and_then(number_of).map(Observed::Number),
            ..observation(
                "sampled-figures",
                "Percent of the visits Google estimated these figures from",
                details.clone(),
            )
        });
        let left_out = self.left_out.then(|| {
            observation(
                "rows-left-out",
                "Google may have left out rows about few visitors or put them together",
                details.clone(),
            )
        });
        sampled.into_iter().chain(left_out).collect()
    }
}

fn number_of(value: f64) -> Option<Number> {
    written(value).as_number().cloned()
}

/// The share of the visits that were read, in percent with one decimal.
fn share_of(sampling: &Row) -> Option<f64> {
    let count = |name: &str| {
        let count = sampling.get(name)?;
        let digits = count.as_str().and_then(|digits| digits.parse().ok());
        digits.or_else(|| number(Some(count))?.as_f64())
    };
    let (read, all): (f64, f64) = count("samplesReadCount").zip(count("samplingSpaceSize"))?;
    let share = (read / all * 1_000.0).round() / 10.0;
    (0.0..=100.0).contains(&share).then_some(share)
}

/// The days of a period that Google may not have finished counting, as a line, or nothing when all are long over.
pub(crate) fn open_days(
    google: Google,
    period: Period,
    now: OffsetDateTime,
) -> Option<Observation> {
    let today = match google {
        Google::SearchConsole => now - CALIFORNIA,
        Google::Analytics => now,
    };
    let first_open = today.date() - Duration::days(OPEN_DAYS - 1);
    let (from, to) = (period.from.max(first_open), period.to);
    (from <= to).then(|| Observation {
        value: Some(Observed::Number(Number::from(days(from, to)))),
        ..observation(
            "open-days",
            "Days Google may not have finished counting",
            Period { from, to }.details(),
        )
    })
}

fn days(from: Date, to: Date) -> i64 {
    (to - from).whole_days() + 1
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::{date, datetime};

    use super::*;

    fn said(metadata: &Value) -> Remarks {
        let answer = json!({ "metadata": metadata });
        Remarks::of(answer.as_object().expect("an object"))
    }

    fn lines(remarks: &Remarks) -> Vec<(String, Option<Value>)> {
        let lines = remarks.lines(&Details::new()).into_iter();
        lines
            .map(|one| (one.kind, one.value.map(|value| json!(value))))
            .collect()
    }

    #[test]
    fn a_report_that_counts_every_visit_has_no_remark() {
        for metadata in [
            json!({}),
            json!({ "currencyCode": "EUR", "timeZone": "Europe/Berlin" }),
            json!({ "subjectToThresholding": false, "dataLossFromOtherRow": false, "samplingMetadatas": [] }),
        ] {
            let remarks = said(&metadata);
            assert!(remarks.is_whole(), "{metadata}");
            assert_eq!(lines(&remarks), []);
        }
    }

    #[test]
    fn estimated_figures_name_the_share_they_come_from() {
        for (sampling, share) in [
            (
                json!({ "samplesReadCount": "1234", "samplingSpaceSize": "10000" }),
                Some(json!(12.3)),
            ),
            (
                json!({ "samplesReadCount": "5", "samplingSpaceSize": "10" }),
                Some(json!(50)),
            ),
            (
                json!({ "samplesReadCount": "5", "samplingSpaceSize": "0" }),
                None,
            ),
            (json!({}), None),
        ] {
            let remarks = said(&json!({ "samplingMetadatas": [sampling] }));
            assert!(!remarks.is_whole());
            assert_eq!(lines(&remarks), [("sampled-figures".to_owned(), share)]);
        }
    }

    #[test]
    fn rows_that_may_be_missing_are_said_once_for_all_pages() {
        let held_back = said(&json!({ "subjectToThresholding": true }));
        let together = said(&json!({ "dataLossFromOtherRow": true }));
        let cut = said(&json!({ "dataTruncationReasons": [{}] }));
        let all = held_back.and(together).and(cut).and(Remarks::default());
        assert_eq!(lines(&all), [("rows-left-out".to_owned(), None)]);
    }

    #[test]
    fn a_period_that_reaches_into_the_last_days_says_how_many_are_open() {
        let now = datetime!(2026-03-10 06:00 UTC);
        let open = |google, from, to| {
            let line = open_days(google, Period { from, to }, now)?;
            let details = line.details.expect("the days");
            Some((
                json!(line.value),
                json!([details["startDate"], details["endDate"]]),
            ))
        };
        let both = [Google::SearchConsole, Google::Analytics];
        for google in both {
            assert_eq!(
                open(google, date!(2026 - 03 - 01), date!(2026 - 03 - 06)),
                None
            );
        }
        // It is still the 9th in California.
        assert_eq!(
            both.map(|google| open(google, date!(2026 - 03 - 01), date!(2026 - 03 - 08))),
            [
                Some((json!(2), json!(["2026-03-07", "2026-03-08"]))),
                Some((json!(1), json!(["2026-03-08", "2026-03-08"]))),
            ]
        );
        assert_eq!(
            open(
                Google::Analytics,
                date!(2026 - 03 - 09),
                date!(2026 - 03 - 10)
            ),
            Some((json!(2), json!(["2026-03-09", "2026-03-10"])))
        );
    }
}
