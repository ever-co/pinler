// SPDX-License-Identifier: Apache-2.0
//! One canonical form of a JSON value, and its SHA-256.
//!
//! The database may give the members of an object back in another order. An approval, a series of runs and the check of a
//! repeated request compare values, so they compare this form. It is the form the product has used from its start:
//!
//! - the members of an object are sorted, lists keep their order;
//! - names that are whole numbers come first, the smallest first, the others follow by their UTF-16 units;
//! - a number is written as the shortest text that reads back as the same 64-bit number, `1.0` as `1`;
//! - there is no space between the parts.
//!
//! ```
//! use ever_pinler_stable_json::canonical;
//! use serde_json::json;
//! assert_eq!(canonical(&json!({"b": 1.0, "a": ["x", null], "10": 1e21})), r#"{"10":1e+21,"a":["x",null],"b":1}"#);
//! ```

use std::fmt::Write;

use serde_json::{Number, Value};
use sha2::{Digest, Sha256};

/// The largest name the old language keeps in the order of numbers.
const LAST_INDEX: u32 = u32::MAX - 1;
/// From here on the old language has no whole number of its own for every number.
const LARGEST_WHOLE: f64 = 9_007_199_254_740_992.0;

/// The canonical text of a value.
pub fn canonical(value: &Value) -> String {
    let mut text = String::new();
    write_value(&mut text, value);
    text
}

/// A number as the canonical text writes it: `12` for `12.0`, `1e+21` for `1e21`.
pub fn number_text(number: f64) -> String {
    let mut text = String::new();
    write_f64(&mut text, number);
    text
}

/// A number as a JSON value that writes a whole number without `.0`. What JSON cannot hold is null.
pub fn number(number: f64) -> Value {
    let is_whole = number.fract() == 0.0 && number.abs() < LARGEST_WHOLE;
    let whole = is_whole.then(|| number_text(number).parse::<i64>().ok());
    whole
        .flatten()
        .map_or_else(|| Value::from(number), Value::from)
}

/// The SHA-256 of the canonical text.
pub fn digest(value: &Value) -> [u8; 32] {
    Sha256::digest(canonical(value).as_bytes()).into()
}

/// The SHA-256 of the canonical text, as 64 lower-case hexadecimal digits.
pub fn sha256(value: &Value) -> String {
    digest(value)
        .iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

fn write_value(text: &mut String, value: &Value) {
    match value {
        Value::Null => text.push_str("null"),
        Value::Bool(true) => text.push_str("true"),
        Value::Bool(false) => text.push_str("false"),
        Value::Number(number) => write_number(text, number),
        Value::String(string) => write_string(text, string),
        Value::Array(items) => {
            text.push('[');
            for (index, item) in items.iter().enumerate() {
                separate(text, index);
                write_value(text, item);
            }
            text.push(']');
        }
        Value::Object(members) => {
            let mut sorted: Vec<(&String, &Value)> = members.iter().collect();
            sorted.sort_by_cached_key(|(name, _)| sort_key(name));
            text.push('{');
            for (index, (name, member)) in sorted.into_iter().enumerate() {
                separate(text, index);
                write_string(text, name);
                text.push(':');
                write_value(text, member);
            }
            text.push('}');
        }
    }
}

fn separate(text: &mut String, index: usize) {
    if index > 0 {
        text.push(',');
    }
}

/// Orders whole numbers before everything else.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    Index(u32),
    Name(Vec<u16>),
}

fn sort_key(name: &str) -> SortKey {
    let index = name
        .parse::<u32>()
        .ok()
        .filter(|index| *index <= LAST_INDEX);
    match index {
        // `01` and `+1` read as numbers and are names all the same.
        Some(index) if index.to_string() == name => SortKey::Index(index),
        _ => SortKey::Name(name.encode_utf16().collect()),
    }
}

fn write_string(text: &mut String, string: &str) {
    // The escapes of the two languages are the same: the short ones, then `\u00xx` in lower case.
    text.push_str(&Value::from(string).to_string());
}

fn write_number(text: &mut String, number: &Number) {
    let Some(value) = number.as_f64() else {
        text.push_str(&number.to_string());
        return;
    };
    write_f64(text, value);
}

/// Writes a number as the old language does: plain digits from 0.000001 up to 21 digits, with an exponent beyond.
fn write_f64(text: &mut String, value: f64) {
    if value == 0.0 {
        text.push('0');
        return;
    }
    if value < 0.0 {
        text.push('-');
    }
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    let digits = mantissa.replace('.', "");
    match exponent {
        -6..=-1 => {
            text.push_str("0.");
            let zeros = exponent.unsigned_abs() as usize - 1;
            text.push_str(&"0".repeat(zeros));
            text.push_str(&digits);
        }
        0..=20 => write_plain(text, &digits, exponent.unsigned_abs() as usize + 1),
        _ => {
            let sign = if exponent < 0 { '-' } else { '+' };
            let _ = write!(text, "{mantissa}e{sign}{}", exponent.unsigned_abs());
        }
    }
}

/// `whole` is how many digits stand before the point.
fn write_plain(text: &mut String, digits: &str, whole: usize) {
    if digits.len() <= whole {
        text.push_str(digits);
        text.push_str(&"0".repeat(whole - digits.len()));
        return;
    }
    let (before, after) = digits.split_at(whole);
    text.push_str(before);
    text.push('.');
    text.push_str(after);
}
