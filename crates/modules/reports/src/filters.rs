// SPDX-License-Identifier: Apache-2.0
//! What a saved view may filter: the windows of an answer comparison, or the days and the two audits of the audit
//! history. The values are checked by hand, so each mistake has the sentence it always had.

use ever_pinler_core::problem::Problem;
use ever_pinler_stable_json::canonical;
use serde_json::{Map, Value, json};
use time::{Date, Month};
use uuid::Uuid;

use crate::query;
use crate::tables::view::Report;

const UNSUPPORTED: &str = "Unsupported filter for this report.";
const NO_OFFSET: &str = "Invalid report offset.";
const NO_DATE: &str = "Choose a valid UTC calendar date.";
const NO_WINDOW: &str = "Each window must contain 1–365 UTC dates.";
const WINDOWS_MEET: &str = "The baseline must end before the current window starts.";
const END_BEFORE_START: &str = "The end date must follow or equal the start date.";
const NO_AUDIT: &str = "Invalid audit run ID.";

const OFFSET: &str = "offset";
const BASELINE: &str = "baselineId";
const CURRENT: &str = "currentId";
/// The largest offset.
const LARGEST_OFFSET: u32 = 2_147_483_647;
/// The most days of a window.
const LONGEST_WINDOW: i64 = 365;

/// Filters that were checked, as they are stored.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Filters(Map<String, Value>);

impl Filters {
    /// The filters of a report, or the refusal of the first wrong one.
    pub(crate) fn of(report: Report, given: &Map<String, Value>) -> Result<Self, Problem> {
        let own: &[&str] = match report {
            Report::AnswerCohorts => &["baselineFrom", "baselineTo", "currentFrom", "currentTo"],
            Report::AuditHistory => &["from", "to", BASELINE, CURRENT],
        };
        let is_known = |name: &String| name == OFFSET || own.contains(&name.as_str());
        if !given.keys().all(is_known) {
            return Err(Problem::bad_request(UNSUPPORTED));
        }
        let mut kept = Self(Map::new());
        if let Some(offset) = given.get(OFFSET) {
            kept.keep(OFFSET, json!(offset_of(offset)?));
        }
        match report {
            Report::AnswerCohorts => kept.windows(given)?,
            Report::AuditHistory => kept.audits(given)?,
        }
        Ok(kept)
    }

    /// The filters of a stored view, which were checked before they were stored.
    pub(crate) fn stored(filters: &Value) -> Self {
        Self(filters.as_object().cloned().unwrap_or_default())
    }

    pub(crate) fn value(&self) -> Value {
        Value::Object(self.0.clone())
    }

    pub(crate) fn members(&self) -> &Map<String, Value> {
        &self.0
    }

    /// The earlier audit it selects.
    pub(crate) fn baseline(&self) -> Option<Uuid> {
        self.audit(BASELINE)
    }

    /// The later audit it selects.
    pub(crate) fn current(&self) -> Option<Uuid> {
        self.audit(CURRENT)
    }

    fn audit(&self, name: &str) -> Option<Uuid> {
        self.0.get(name)?.as_str()?.parse().ok()
    }

    fn keep(&mut self, name: &str, value: Value) {
        self.0.insert(name.to_owned(), value);
    }

    /// A day is kept as it was written, once it is one.
    fn day(&mut self, name: &str, given: Option<&Value>) -> Result<Date, Problem> {
        let text = given.and_then(Value::as_str);
        let day = text.and_then(day_of);
        let (text, day) = text.zip(day).ok_or_else(|| Problem::bad_request(NO_DATE))?;
        self.keep(name, json!(text));
        Ok(day)
    }

    /// All four days are needed.
    fn windows(&mut self, given: &Map<String, Value>) -> Result<(), Problem> {
        let mut day = |name: &str| self.day(name, given.get(name));
        let baseline = (day("baselineFrom")?, day("baselineTo")?);
        let current = (day("currentFrom")?, day("currentTo")?);
        let is_window = |(from, to): (Date, Date)| {
            let days = (to - from).whole_days() + 1;
            (1..=LONGEST_WINDOW).contains(&days)
        };
        if !is_window(baseline) || !is_window(current) {
            return Err(Problem::bad_request(NO_WINDOW));
        }
        if baseline.1 >= current.0 {
            return Err(Problem::bad_request(WINDOWS_MEET));
        }
        Ok(())
    }

    /// Every filter may be left out.
    fn audits(&mut self, given: &Map<String, Value>) -> Result<(), Problem> {
        let mut day = |name: &str| {
            let value = given.get(name);
            value.map(|value| self.day(name, Some(value))).transpose()
        };
        let (from, to) = (day("from")?, day("to")?);
        if from.zip(to).is_some_and(|(from, to)| from > to) {
            return Err(Problem::bad_request(END_BEFORE_START));
        }
        for name in [BASELINE, CURRENT] {
            let Some(value) = given.get(name) else {
                continue;
            };
            let id = value.as_str().and_then(|text| query::id(text).ok());
            let id = id.ok_or_else(|| Problem::bad_request(NO_AUDIT))?;
            self.keep(name, json!(id));
        }
        Ok(())
    }
}

/// A whole number from 0. `10.0` is 10, as it always was.
fn offset_of(value: &Value) -> Result<u32, Problem> {
    let number = value.is_number().then(|| canonical(value).parse().ok());
    let offset = number
        .flatten()
        .filter(|offset: &u32| *offset <= LARGEST_OFFSET);
    offset.ok_or_else(|| Problem::bad_request(NO_OFFSET))
}

/// A day written as `YYYY-MM-DD` in ASCII digits, from the year 1 on.
fn day_of(text: &str) -> Option<Date> {
    let mut parts = text.splitn(3, '-');
    let mut number = |digits: usize| {
        let part = parts.next().filter(|part| part.len() == digits)?;
        let is_written = part.bytes().all(|byte| byte.is_ascii_digit());
        is_written.then(|| part.parse::<u16>().ok()).flatten()
    };
    let year = number(4).filter(|year| *year > 0)?;
    let (month, day) = (number(2)?, number(2)?);
    let month = Month::try_from(u8::try_from(month).ok()?).ok()?;
    Date::from_calendar_date(year.into(), month, u8::try_from(day).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(report: Report, given: &Value) -> Option<String> {
        let given = given.as_object().expect("filters");
        let refused = Filters::of(report, given).err();
        refused.map(|problem| problem.message)
    }

    fn windows(change: &Value) -> Value {
        let mut all = json!({
            "baselineFrom": "2025-01-01", "baselineTo": "2025-01-31",
            "currentFrom": "2025-02-01", "currentTo": "2025-02-28",
        });
        for (name, value) in change.as_object().expect("filters") {
            all[name] = value.clone();
        }
        all
    }

    #[test]
    fn two_windows_are_checked_as_they_always_were() {
        let ask = |change: Value| refusal(Report::AnswerCohorts, &windows(&change));
        for (change, sentence) in [
            (json!({ "from": "2025-01-01" }), UNSUPPORTED),
            (json!({ "offset": -1 }), NO_OFFSET),
            (json!({ "offset": 1.5 }), NO_OFFSET),
            (json!({ "offset": 2_147_483_648_u32 }), NO_OFFSET),
            (json!({ "offset": "10" }), NO_OFFSET),
            (json!({ "baselineTo": "2025-02-30" }), NO_DATE),
            (json!({ "baselineTo": "2025-2-1" }), NO_DATE),
            (json!({ "baselineTo": "0000-01-01" }), NO_DATE),
            (json!({ "baselineTo": null }), NO_DATE),
            (json!({ "baselineFrom": "2024-02-01" }), NO_WINDOW),
            (json!({ "currentTo": "2025-01-31" }), NO_WINDOW),
            (json!({ "baselineTo": "2025-02-01" }), WINDOWS_MEET),
        ] {
            assert_eq!(ask(change.clone()).as_deref(), Some(sentence), "{change}");
        }
        assert_eq!(
            ask(json!({ "baselineFrom": "2024-02-02" })),
            None,
            "365 days"
        );
        assert_eq!(
            ask(json!({ "baselineFrom": "2025-01-31" })),
            None,
            "one day"
        );
        assert_eq!(
            refusal(Report::AnswerCohorts, &json!({})).as_deref(),
            Some(NO_DATE)
        );
    }

    #[test]
    fn the_audit_history_needs_no_filter_and_takes_each_alone() {
        let id = "707A755F-3E17-4B7C-9352-A1EB261F0AE7";
        let ask = |given: Value| refusal(Report::AuditHistory, &given);
        for (given, sentence) in [
            (json!({ "baselineFrom": "2025-01-01" }), UNSUPPORTED),
            (
                json!({ "from": "2025-02-02", "to": "2025-02-01" }),
                END_BEFORE_START,
            ),
            (json!({ "to": "yesterday" }), NO_DATE),
            (json!({ "currentId": "7" }), NO_AUDIT),
            (json!({ "baselineId": null }), NO_AUDIT),
        ] {
            assert_eq!(ask(given.clone()).as_deref(), Some(sentence), "{given}");
        }
        for given in [
            json!({}),
            json!({ "from": "2025-02-01" }),
            json!({ "currentId": id }),
        ] {
            assert_eq!(ask(given.clone()), None, "{given}");
        }
        let given = json!({ "offset": 10.0, "baselineId": id });
        let given = given.as_object().expect("filters");
        let kept = Filters::of(Report::AuditHistory, given).expect("filters");
        let small = id.to_lowercase();
        assert_eq!(kept.value(), json!({ "offset": 10, "baselineId": small }));
        assert_eq!(kept.baseline().map(|id| id.to_string()), Some(small));
        assert_eq!(kept.current(), None);
    }
}
