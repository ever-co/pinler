// SPDX-License-Identifier: Apache-2.0
//! The numbers in an answer: how many there are of something, and whether an answer repeats what was asked.

use ever_pinler_supplier_evidence::values::number;
use serde_json::{Number, Value};

/// The largest whole number every reader of the result can hold.
const LARGEST_COUNT: u64 = 9_007_199_254_740_991;

/// How many of something: a whole number that is not negative. Anything else is unknown.
pub(crate) fn count(value: Option<&Value>) -> Option<Number> {
    let count = number(value)?;
    let is_count = count.as_u64().is_some_and(|count| count <= LARGEST_COUNT);
    is_count.then_some(count)
}

/// Whether both are the same value. A number is the same however it was written.
pub(crate) fn is_same(asked: &Value, said: &Value) -> bool {
    match (number(Some(asked)), number(Some(said))) {
        (Some(asked), Some(said)) => asked == said,
        _ => asked == said,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_count_is_whole_and_not_negative() {
        let written = |value: Value| count(Some(&value)).map(|count| count.to_string());
        assert_eq!(written(json!(0)).as_deref(), Some("0"));
        assert_eq!(written(json!(12.0)).as_deref(), Some("12"));
        assert_eq!(
            written(json!(LARGEST_COUNT)),
            Some(LARGEST_COUNT.to_string())
        );
        for unknown in [
            json!(LARGEST_COUNT + 1),
            json!(-4),
            json!(2.5),
            json!("9"),
            Value::Null,
        ] {
            assert_eq!(count(Some(&unknown)), None, "{unknown}");
        }
        assert_eq!(count(None), None);
    }

    #[test]
    fn a_number_is_the_same_however_it_was_written() {
        assert!(is_same(&json!(2840), &json!(2840.0)));
        assert!(is_same(&json!("en"), &json!("en")));
        assert!(!is_same(&json!(2840), &json!("2840")));
        assert!(!is_same(&json!("en"), &Value::Null));
    }
}
