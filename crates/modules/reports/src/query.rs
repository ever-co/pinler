// SPDX-License-Identifier: Apache-2.0
//! The query of the two routes of reports, read as they always read it: an id, two pages, a key, each refused with its
//! own sentence.

use ever_pinler_core::problem::Problem;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::reading::Page;

const INVALID_PAGE: &str = "Invalid page parameter.";
const OUTSIDE: &str = "Page parameter outside supported range.";
const NO_STATE: &str = "Select active or archived views.";
const NOT_AN_ID: &str = "Validation failed (uuid is expected)";
/// What a reader gets when the key of a group is not one.
pub(crate) const INVALID_GROUP: &str = "Invalid evidence group.";

/// The most entries of a page.
const MOST: u64 = 200;
/// The largest offset.
const LARGEST_OFFSET: u64 = 2_147_483_647;

/// The page of a list, as the API document shows it. The routes read the query themselves, with [`Asked`].
#[derive(IntoParams)]
#[into_params(parameter_in = Query)]
#[expect(dead_code, reason = "it only describes the query")]
pub(crate) struct ListQuery {
    /// Maximum results in a page.
    #[param(minimum = 1, maximum = 200, default = 50)]
    limit: Option<u32>,
    /// Number of rows to skip.
    #[param(minimum = 0, maximum = 2_147_483_647, default = 0)]
    offset: Option<u32>,
}

/// The one approval of a list, as the API document shows it. The route reads the query itself, with [`Asked`].
#[derive(IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[expect(dead_code, reason = "it only describes the query")]
pub(crate) struct ApprovalQuery {
    /// Only this approval, whatever page it is on.
    #[param(required = false, nullable = false)]
    approval_id: Option<Uuid>,
}

/// The page of a report, as the API document shows it. The routes read the query themselves, with [`Asked`].
#[derive(IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[expect(dead_code, reason = "it only describes the query")]
pub(crate) struct ReportQuery {
    /// Maximum results in a page.
    #[param(minimum = 1, maximum = 200, default = 50)]
    limit: Option<u32>,
    /// Number of rows to skip.
    #[param(minimum = 0, maximum = 2_147_483_647, default = 0)]
    offset: Option<u32>,
    /// Restrict the page to a returned group key.
    #[param(pattern = "^[a-f0-9]{64}$")]
    group: Option<String>,
    /// Evidence records per group.
    #[param(minimum = 1, maximum = 20, default = 3)]
    evidence_limit: Option<u32>,
    /// Evidence records of a group to skip.
    #[param(minimum = 0, maximum = 2_147_483_647, default = 0)]
    evidence_offset: Option<u32>,
}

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

    /// The groups asked: `limit` from 1 to 200, 50 when left out, and `offset`.
    pub(crate) fn groups(&self) -> Result<Page, Problem> {
        self.page("limit", "offset", 50)
    }

    /// The evidence asked: `evidenceLimit` from 1 to 200, 3 when left out, and `evidenceOffset`. Whether more than 20 is
    /// too many is said later, once the project and the report are found.
    pub(crate) fn evidence(&self) -> Result<Page, Problem> {
        self.page("evidenceLimit", "evidenceOffset", 3)
    }

    fn page(&self, limit: &str, offset: &str, usual: u64) -> Result<Page, Problem> {
        let limit = self.number(limit, usual, 1, MOST)?;
        let offset = self.number(offset, 0, 0, LARGEST_OFFSET)?;
        Ok(Page { limit, offset })
    }

    fn number(&self, name: &str, usual: u64, least: u64, most: u64) -> Result<u64, Problem> {
        let value = match self.given(name) {
            Given::Not => return Ok(usual),
            Given::Once(value) => value,
            Given::Twice => return Err(Problem::bad_request(INVALID_PAGE)),
        };
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Problem::bad_request(INVALID_PAGE));
        }
        let digits = value.trim_start_matches('0');
        let number = if digits.is_empty() {
            Some(0)
        } else {
            digits.parse::<u64>().ok()
        };
        let inside = number.filter(|number| (least..=most).contains(number));
        inside.ok_or_else(|| Problem::bad_request(OUTSIDE))
    }

    /// Whether the archived views are asked, and not the active ones.
    pub(crate) fn is_archived(&self) -> Result<bool, Problem> {
        match self.given("state") {
            Given::Not | Given::Once("active") => Ok(false),
            Given::Once("archived") => Ok(true),
            Given::Once(_) | Given::Twice => Err(Problem::bad_request(NO_STATE)),
        }
    }

    /// The one approval asked.
    pub(crate) fn approval(&self) -> Result<Option<Uuid>, Problem> {
        match self.given("approvalId") {
            Given::Not => Ok(None),
            Given::Once(value) => id(value).map(Some),
            Given::Twice => Err(Problem::bad_request(NOT_AN_ID)),
        }
    }

    /// The key of the one group asked, as it was sent: whether it is one is said later.
    pub(crate) fn group(&self) -> Option<Result<&str, Problem>> {
        match self.given("group") {
            Given::Not => None,
            Given::Once(value) => Some(Ok(value)),
            Given::Twice => Some(Err(Problem::bad_request(INVALID_GROUP))),
        }
    }
}

/// An id written as 36 characters, four dashes between hexadecimal digits, small or capital.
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

    fn groups(query: &str) -> Result<(u64, u64), String> {
        let page = Asked::of(Some(query))
            .groups()
            .map_err(|problem| problem.message)?;
        Ok((page.limit, page.offset))
    }

    fn evidence(query: &str) -> Result<(u64, u64), String> {
        let page = Asked::of(Some(query))
            .evidence()
            .map_err(|problem| problem.message)?;
        Ok((page.limit, page.offset))
    }

    #[test]
    fn pages_are_read_as_they_always_were() {
        assert_eq!(groups(""), Ok((50, 0)));
        assert_eq!(evidence(""), Ok((3, 0)));
        assert_eq!(
            groups("limit=200&offset=2147483647"),
            Ok((200, 2_147_483_647))
        );
        assert_eq!(evidence("evidenceLimit=200&evidenceOffset=7"), Ok((200, 7)));
        assert_eq!(groups("limit=007"), Ok((7, 0)));
        for (query, sentence) in [
            ("limit=0", OUTSIDE),
            ("limit=201", OUTSIDE),
            ("offset=2147483648", OUTSIDE),
            ("limit=99999999999999999999999", OUTSIDE),
            ("limit=", INVALID_PAGE),
            ("limit=-1", INVALID_PAGE),
            ("limit=%2B5", INVALID_PAGE),
            ("limit=%D9%A5", INVALID_PAGE),
            ("limit=1.5", INVALID_PAGE),
            ("limit=1&limit=2", INVALID_PAGE),
            ("limit=x&offset=2147483648", INVALID_PAGE),
            ("limit=0&offset=x", OUTSIDE),
        ] {
            assert_eq!(groups(query), Err(sentence.to_owned()), "{query}");
        }
        for (query, sentence) in [
            ("evidenceLimit=0", OUTSIDE),
            ("evidenceLimit=201", OUTSIDE),
            ("evidenceLimit=", INVALID_PAGE),
            ("evidenceLimit=three", INVALID_PAGE),
            ("evidenceOffset=-1", INVALID_PAGE),
        ] {
            assert_eq!(evidence(query), Err(sentence.to_owned()), "{query}");
        }
    }

    #[test]
    fn a_group_sent_twice_is_no_group() {
        assert!(Asked::of(Some("")).group().is_none());
        let twice = Asked::of(Some("group=a&group=a"));
        let sentence = twice
            .group()
            .and_then(Result::err)
            .map(|problem| problem.message);
        assert_eq!(sentence.as_deref(), Some(INVALID_GROUP));
        let once = Asked::of(Some("group=abc%0A"));
        assert_eq!(once.group().and_then(Result::ok), Some("abc\n"));
    }

    #[test]
    fn a_list_holds_active_views_or_archived_ones() {
        let asked = |query: &str| {
            let archived = Asked::of(Some(query)).is_archived();
            archived.map_err(|problem| problem.message)
        };
        assert_eq!(asked(""), Ok(false));
        assert_eq!(asked("state=active"), Ok(false));
        assert_eq!(asked("state=archived"), Ok(true));
        for wrong in ["state=", "state=all", "state=active&state=archived"] {
            assert_eq!(asked(wrong), Err(NO_STATE.to_owned()), "{wrong}");
        }
    }

    #[test]
    fn an_id_is_36_characters_of_any_case() {
        assert!(id("CA985098-4D89-45AA-9ECF-C55F3C935716").is_ok());
        for wrong in [
            "not-an-id",
            "ca985098-4d89-45aa-9ecf-c55f3c93571",
            "ca985098d4d89-45aa-9ecf-c55f3c935716",
        ] {
            assert_eq!(
                id(wrong).map_err(|problem| problem.message),
                Err(NOT_AN_ID.to_owned())
            );
        }
    }
}
