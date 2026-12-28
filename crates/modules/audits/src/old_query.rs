// SPDX-License-Identifier: Apache-2.0
//! The query of the three routes of the audit history, read the way they always read it: ids, paging, dates, each
//! refused with its own sentence.

use ever_pinler_core::problem::Problem;
use time::{Date, Month};
use uuid::Uuid;

/// The most entries of one page.
const MOST: u64 = 50;
/// A limit up to this is a number the routes know, above it is out of range.
const MOST_KNOWN: u64 = 200;
/// The largest offset.
const LARGEST_OFFSET: u64 = 2_147_483_647;
/// The largest whole number a client reads exactly.
const LARGEST_EXACT: u128 = 9_007_199_254_740_991;

const INVALID_PAGE: &str = "Invalid page parameter.";
const OUTSIDE: &str = "Page parameter outside supported range.";
const TOO_MANY: &str = "Audit history pages allow up to 50 entries.";
const DATE_FORMAT: &str = "Use a UTC date in YYYY-MM-DD format.";
const INVALID_DATE: &str = "Invalid UTC date.";
const END_BEFORE_START: &str = "The end date must follow or equal the start date.";
const NOT_AN_ID: &str = "Validation failed (uuid is expected)";
const NO_ANCHOR: &str = "The value passed as UUID is not a string";

/// The pairs of a query, decoded.
pub(crate) struct Asked(Vec<(String, String)>);

/// A value given once, given twice or more, or not given.
enum Given<'a> {
    Not,
    Once(&'a str),
    Twice,
}

impl Asked {
    pub(crate) fn of(raw: Option<&str>) -> Self {
        let raw = raw.unwrap_or_default().as_bytes();
        let pairs = url::form_urlencoded::parse(raw)
            .map(|(name, value)| (name.into_owned(), value.into_owned()));
        Self(pairs.collect())
    }

    fn given(&self, name: &str) -> Given<'_> {
        let mut found = self
            .0
            .iter()
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.as_str());
        match (found.next(), found.next()) {
            (None, _) => Given::Not,
            (Some(value), None) => Given::Once(value),
            (Some(_), Some(_)) => Given::Twice,
        }
    }

    /// The limit and the offset: 10 and 0 when left out.
    pub(crate) fn paging(&self) -> Result<(u64, u64), Problem> {
        let limit = match self.given("limit") {
            Given::Not => 10,
            Given::Once(value) => whole(value)?,
            Given::Twice => return Err(Problem::bad_request(INVALID_PAGE)),
        };
        if limit == 0 || limit > MOST_KNOWN {
            return Err(Problem::bad_request(OUTSIDE));
        }
        let offset = match self.given("offset") {
            Given::Not => 0,
            Given::Once(value) => whole(value)?,
            Given::Twice => return Err(Problem::bad_request(INVALID_PAGE)),
        };
        if offset > LARGEST_OFFSET {
            return Err(Problem::bad_request(OUTSIDE));
        }
        if limit > MOST {
            return Err(Problem::bad_request(TOO_MANY));
        }
        Ok((limit, offset))
    }

    /// The days from and to, both included.
    pub(crate) fn dates(&self) -> Result<(Option<Date>, Option<Date>), Problem> {
        let from = self.date("from")?;
        let to = self.date("to")?;
        if let (Some(from), Some(to)) = (from, to)
            && to < from
        {
            return Err(Problem::bad_request(END_BEFORE_START));
        }
        Ok((from, to))
    }

    fn date(&self, name: &str) -> Result<Option<Date>, Problem> {
        match self.given(name) {
            Given::Not => Ok(None),
            Given::Once(value) => day(value).map(Some),
            Given::Twice => Err(Problem::bad_request(DATE_FORMAT)),
        }
    }

    /// The audit a campaign is chosen by.
    pub(crate) fn anchor(&self) -> Result<Uuid, Problem> {
        match self.given("anchorRunId") {
            Given::Once(value) => id(value),
            Given::Not | Given::Twice => Err(Problem::bad_request(NO_ANCHOR)),
        }
    }
}

/// A whole number written in ASCII digits alone.
fn whole(value: &str) -> Result<u64, Problem> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Problem::bad_request(INVALID_PAGE));
    }
    let digits = value.trim_start_matches('0');
    if digits.len() > 16 {
        return Err(Problem::bad_request(OUTSIDE));
    }
    let number: u128 = digits.parse().unwrap_or_default();
    if number > LARGEST_EXACT {
        return Err(Problem::bad_request(OUTSIDE));
    }
    u64::try_from(number).map_err(|_| Problem::bad_request(OUTSIDE))
}

/// A day written as `YYYY-MM-DD` in ASCII digits, from the year 1 on.
fn day(value: &str) -> Result<Date, Problem> {
    let bytes = value.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(at, byte)| at == 4 || at == 7 || byte.is_ascii_digit());
    if !shaped || &value[..4] == "0000" {
        return Err(Problem::bad_request(DATE_FORMAT));
    }
    let number = |range: std::ops::Range<usize>| value[range].parse::<u16>().unwrap_or_default();
    let month = u8::try_from(number(5..7))
        .ok()
        .and_then(|month| Month::try_from(month).ok());
    let day = u8::try_from(number(8..10)).unwrap_or_default();
    let year = i32::from(number(0..4));
    let found = month.and_then(|month| Date::from_calendar_date(year, month, day).ok());
    found.ok_or_else(|| Problem::bad_request(INVALID_DATE))
}

/// An id written as 36 characters, four dashes between hexadecimal digits.
pub(crate) fn id(value: &str) -> Result<Uuid, Problem> {
    let bytes = value.as_bytes();
    let dashes = [8, 13, 18, 23];
    let shaped = bytes.len() == 36
        && bytes.iter().enumerate().all(|(at, byte)| {
            if dashes.contains(&at) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        });
    let parsed = shaped.then(|| Uuid::parse_str(value).ok()).flatten();
    parsed.ok_or_else(|| Problem::bad_request(NOT_AN_ID))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paging(query: &str) -> Result<(u64, u64), String> {
        Asked::of(Some(query))
            .paging()
            .map_err(|problem| problem.message)
    }

    fn dates(query: &str) -> Result<(Option<Date>, Option<Date>), String> {
        Asked::of(Some(query))
            .dates()
            .map_err(|problem| problem.message)
    }

    #[test]
    fn paging_is_read_as_it_always_was() {
        assert_eq!(paging(""), Ok((10, 0)));
        assert_eq!(paging("limit=50&offset=7"), Ok((50, 7)));
        for (query, sentence) in [
            ("limit=51", TOO_MANY),
            ("limit=200", TOO_MANY),
            ("limit=0", OUTSIDE),
            ("limit=201", OUTSIDE),
            ("limit=9007199254740993", OUTSIDE),
            ("offset=2147483648", OUTSIDE),
            ("limit=-1", INVALID_PAGE),
            ("limit=1.5", INVALID_PAGE),
            ("limit=", INVALID_PAGE),
            ("limit=1&limit=2", INVALID_PAGE),
            ("limit=%2B5", INVALID_PAGE),
            ("limit=%D9%A5", INVALID_PAGE),
            ("limit=51&offset=x", INVALID_PAGE),
            ("limit=51&offset=-1", INVALID_PAGE),
            ("limit=51&offset=2147483648", OUTSIDE),
            ("limit=51&offset=0", TOO_MANY),
        ] {
            assert_eq!(paging(query), Err(sentence.to_owned()), "{query}");
        }
    }

    #[test]
    fn days_are_read_as_they_always_were() {
        let first = Date::from_calendar_date(2025, Month::February, 1).ok();
        assert_eq!(dates("from=2025-02-01&to=2025-02-01"), Ok((first, first)));
        for (query, sentence) in [
            ("from=2025-02-30", INVALID_DATE),
            ("from=1900-02-29", INVALID_DATE),
            ("from=2025-13-01", INVALID_DATE),
            ("from=0000-01-01", DATE_FORMAT),
            ("from=2025-2-1", DATE_FORMAT),
            ("from=12025-01-01", DATE_FORMAT),
            ("from=2025-02-01&from=2025-02-02", DATE_FORMAT),
            ("from=2025-02-30&to=bad", INVALID_DATE),
            ("from=2025-02-02&to=2025-02-01", END_BEFORE_START),
        ] {
            assert_eq!(dates(query), Err(sentence.to_owned()), "{query}");
        }
    }

    #[test]
    fn an_id_has_its_one_written_form() {
        assert!(id("707A755F-3E17-4B7C-9352-A1EB261F0AE7").is_ok());
        for wrong in [
            "bad",
            "707a755f3e174b7c9352a1eb261f0ae7",
            "{707a755f-3e17-4b7c-9352-a1eb261f0ae7}",
        ] {
            assert_eq!(
                id(wrong).map_err(|problem| problem.message),
                Err(NOT_AN_ID.to_owned())
            );
        }
        assert_eq!(
            Asked::of(None).anchor().map_err(|problem| problem.message),
            Err(NO_ANCHOR.to_owned())
        );
    }
}
