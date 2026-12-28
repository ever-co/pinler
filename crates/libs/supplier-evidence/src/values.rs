// SPDX-License-Identifier: Apache-2.0
//! The members of a supplier's answer. Each may be missing or of another kind, and then it is empty, never an error: one
//! odd row must not lose an answer that was paid for.

use std::sync::LazyLock;

use ever_pinler_stable_json::number as whole_if_whole;
use serde_json::{Map, Number, Value};

static EMPTY: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);

/// The objects of a list. Anything else in it is left out, and what is no list has none.
pub fn rows(value: Option<&Value>) -> impl Iterator<Item = &Map<String, Value>> {
    list(value)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_object)
}

/// The list, when it is one.
#[must_use]
pub fn list(value: Option<&Value>) -> Option<&[Value]> {
    value.and_then(Value::as_array).map(Vec::as_slice)
}

/// The object, or an empty one.
#[must_use]
pub fn object(value: Option<&Value>) -> &Map<String, Value> {
    value.and_then(Value::as_object).unwrap_or(&EMPTY)
}

/// The text, or an empty one.
#[must_use]
pub fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

/// The number, a whole one without a fraction written behind it.
#[must_use]
pub fn number(value: Option<&Value>) -> Option<Number> {
    let number = value.and_then(Value::as_number)?;
    if number.is_f64() {
        let written = whole_if_whole(number.as_f64()?);
        return written.as_number().cloned();
    }
    Some(number.clone())
}

/// Whether a member says something: `error: ""`, `false`, `0` and `null` do not.
#[must_use]
pub fn is_set(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(is_true)) => *is_true,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_member_of_another_kind_is_empty() {
        let odd = json!({ "rows": [{ "a": 1 }, null, 7, ["b"], {}], "name": 7, "count": "3", "place": [] });
        assert_eq!(rows(odd.get("rows")).count(), 2);
        assert_eq!(rows(odd.get("name")).count(), 0);
        assert_eq!(list(odd.get("place")), Some([].as_slice()));
        assert_eq!(list(odd.get("absent")), None);
        assert!(object(odd.get("place")).is_empty());
        assert_eq!(text(odd.get("name")), "");
        assert_eq!(number(odd.get("count")), None);
    }

    #[test]
    fn a_whole_number_loses_its_fraction_and_no_other_does() {
        let read = |value: Value| number(Some(&value)).map(|number| number.to_string());
        assert_eq!(read(json!(3.0)).as_deref(), Some("3"));
        assert_eq!(read(json!(4.2)).as_deref(), Some("4.2"));
        assert_eq!(read(json!(-1)).as_deref(), Some("-1"));
        assert_eq!(read(json!(1e300)).as_deref(), Some("1e+300"));
    }

    #[test]
    fn an_error_member_counts_only_when_it_says_something() {
        for silent in [json!(null), json!(""), json!(0), json!(false)] {
            assert!(!is_set(Some(&silent)), "{silent}");
        }
        for said in [json!("quota"), json!(1), json!(true), json!({}), json!([])] {
            assert!(is_set(Some(&said)), "{said}");
        }
        assert!(!is_set(None));
    }
}
