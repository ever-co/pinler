// SPDX-License-Identifier: Apache-2.0
//! A member of a request that may hold anything, read as the text or the number people always got from it.
//!
//! Some fields take a number or its text, such as a count from a form. The rules are those of the language of the old
//! server, so `"12"`, `" 12 "`, `"1e2"` and `"0x10"` stay numbers and a number is written without `.0`.

use ever_pinler_stable_json::number_text;
use serde_json::Value;

use crate::characters::trim;

/// The text of a value. A missing value has none, a list is its texts with commas between.
pub fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(is_true) => is_true.to_string(),
        Value::Number(number) => number
            .as_f64()
            .map_or_else(|| number.to_string(), number_text),
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let texts: Vec<String> = items.iter().map(text).collect();
            texts.join(",")
        }
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// The number a text stands for. A blank text is 0, and what is no number has none.
pub fn number(text: &str) -> Option<f64> {
    let text = trim(text);
    if text.is_empty() {
        return Some(0.0);
    }
    match text {
        "Infinity" | "+Infinity" => return Some(f64::INFINITY),
        "-Infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    let is_plain = |byte: u8| byte.is_ascii_digit() || b"+-.eE".contains(&byte);
    if !text.bytes().all(is_plain) {
        return in_another_base(text);
    }
    text.parse().ok()
}

/// `0x10`, `0o17` or `0b101`.
fn in_another_base(text: &str) -> Option<f64> {
    let mut signs = text.chars();
    let base = match (signs.next()?, signs.next()?.to_ascii_lowercase()) {
        ('0', 'x') => 16,
        ('0', 'o') => 8,
        ('0', 'b') => 2,
        _ => return None,
    };
    let digits = signs.as_str();
    if digits.is_empty() {
        return None;
    }
    let worth = |total: f64, digit: char| {
        let digit = digit.to_digit(base)?;
        Some(total * f64::from(base) + f64::from(digit))
    };
    digits.chars().try_fold(0.0, worth)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn any_value_has_a_text() {
        assert_eq!(text(&Value::Null), "");
        assert_eq!(text(&json!(true)), "true");
        assert_eq!(text(&json!(12.0)), "12");
        assert_eq!(text(&json!(1e21)), "1e+21");
        assert_eq!(text(&json!(["a", null, [1, 2]])), "a,,1,2");
        assert_eq!(text(&json!({"a": 1})), "[object Object]");
    }

    #[test]
    fn a_text_may_stand_for_a_number() {
        let numbers = [
            ("", 0.0),
            (" 12 ", 12.0),
            ("1e2", 100.0),
            ("0x10", 16.0),
            ("0B101", 5.0),
            ("0o17", 15.0),
            ("+.5", 0.5),
            ("5.", 5.0),
            ("Infinity", f64::INFINITY),
        ];
        for (written, meant) in numbers {
            assert_eq!(number(written), Some(meant), "{written:?}");
        }
        for written in [
            "abc", "0x", "0xg", "-0x10", "1e", ".", "1,5", "inf", "nan", "infinity",
        ] {
            assert_eq!(number(written), None, "{written:?}");
        }
    }
}
