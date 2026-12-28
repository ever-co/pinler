// SPDX-License-Identifier: Apache-2.0

use serde_json::Value;

use crate::expression::tidy;

/// Whether there is a value. Null and an empty text are none.
pub(crate) const fn has_value(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

/// How a value stands in a text, or nothing for a list and an object. A whole number has no fraction.
pub(crate) fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) if number.is_f64() => {
            Some(tidy(number.as_f64().unwrap_or_default()).to_string())
        }
        Value::Null | Value::Array(_) | Value::Object(_) => None,
        other => Some(other.to_string()),
    }
}

/// The number a value stands for.
pub(crate) fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let is_number =
                |one: char| one.is_ascii_digit() || matches!(one, '.' | '-' | '+' | 'e' | 'E');
            let text = text.trim();
            let number: f64 = text.chars().all(is_number).then(|| text.parse().ok())??;
            number.is_finite().then_some(number)
        }
        _ => None,
    }
}
