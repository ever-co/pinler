// SPDX-License-Identifier: Apache-2.0
//! What a supplier of searches says about how a search ended.

use ever_pinler_text_rules::characters::trim;
use serde_json::{Map, Value};

use crate::values::{is_set, object, text};

/// How the suppliers end the sentence about a search the search engine had nothing to show for, such as `Google hasn't
/// returned any results for this query.` and `Google Maps didn't return any results.`
const NOTHING: [&str; 2] = [
    "hasn't returned any results for this query.",
    "didn't return any results.",
];

/// Whether the search was made and the search engine had nothing to show for it. The suppliers write that as an error,
/// although the search succeeded, and it is worth knowing: nobody ranks for a phrase without results.
#[must_use]
pub fn found_nothing(answer: &Map<String, Value>) -> bool {
    let status = text(object(answer.get("search_metadata")).get("status"));
    let said = trim(text(answer.get("error")));
    status.eq_ignore_ascii_case("success") && NOTHING.iter().any(|end| said.ends_with(end))
}

/// Whether the supplier names something that went wrong with the search.
#[must_use]
pub fn names_an_error(answer: &Map<String, Value>) -> bool {
    is_set(answer.get("error")) && !found_nothing(answer)
}

/// How many rows a list of an answer has, or nothing when it has no such list. A search that found nothing has none.
#[must_use]
pub fn supplied_rows(answer: &Map<String, Value>, list: Option<&[Value]>) -> Option<u64> {
    let none = found_nothing(answer).then_some(0);
    list.map(|rows| rows.len() as u64).or(none)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer(status: &str, error: &Value) -> Map<String, Value> {
        let answer = json!({ "search_metadata": { "status": status }, "error": error });
        answer.as_object().cloned().expect("an object")
    }

    #[test]
    fn a_search_that_succeeded_and_found_nothing_is_no_failure() {
        for sentence in [
            "Google hasn't returned any results for this query.",
            "Google News hasn't returned any results for this query. ",
            "Google Maps didn't return any results.",
        ] {
            let answer = answer("Success", &json!(sentence));
            assert!(found_nothing(&answer), "{sentence}");
            assert!(!names_an_error(&answer), "{sentence}");
            assert_eq!(supplied_rows(&answer, None), Some(0));
        }
    }

    #[test]
    fn any_other_error_stays_one() {
        let nothing = json!("Google hasn't returned any results for this query.");
        for (status, error) in [
            ("Error", &nothing),
            ("", &nothing),
            ("Success", &json!("Your account has run out of searches.")),
            ("Success", &json!({ "message": "declined" })),
        ] {
            let answer = answer(status, error);
            assert!(!found_nothing(&answer), "{status} {error}");
            assert!(names_an_error(&answer), "{status} {error}");
            assert_eq!(supplied_rows(&answer, None), None);
        }
        assert!(!names_an_error(&answer("Success", &Value::Null)));
    }

    #[test]
    fn the_rows_of_a_list_are_counted_as_they_came() {
        let answer = answer("Success", &Value::Null);
        assert_eq!(supplied_rows(&answer, None), None);
        assert_eq!(supplied_rows(&answer, Some(&[])), Some(0));
        assert_eq!(
            supplied_rows(&answer, Some(&[json!({}), json!(7)])),
            Some(2)
        );
    }
}
