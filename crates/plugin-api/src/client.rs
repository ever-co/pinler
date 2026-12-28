// SPDX-License-Identifier: Apache-2.0
//! What the client of every contract does around a call. A module reaches a plugin only through the client of its
//! contract, so these checks hold whatever the plugin did.

use std::io::Write;

use ever_pinler_core::contract::CallError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The largest result of one call as JSON: a research run, and every other contract that keeps what it was given.
pub const LARGEST_RESULT: u64 = 16 * 1024 * 1024;

/// Counts the bytes of JSON and stops at a limit, so a result far too large is never written out whole.
struct Counter {
    written: u64,
    limit: u64,
}

impl Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.written = self.written.saturating_add(bytes.len() as u64);
        if self.written > self.limit {
            return Err(std::io::Error::other("over the limit"));
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Refuses a value that is longer than `limit` bytes as JSON, as a permanent error with the code `too_large`.
pub fn within_size<T: Serialize>(value: &T, limit: u64) -> Result<(), CallError> {
    let mut counter = Counter { written: 0, limit };
    if serde_json::to_writer(&mut counter, value).is_ok() {
        return Ok(());
    }
    let log = format!("the result is longer than {limit} bytes as JSON");
    Err(CallError::permanent("too_large", log))
}

/// How JSON writes the character U+0000.
const ZERO: &[u8; 6] = b"\\u0000";

/// Looks for a zero character in JSON while it is written, and keeps none of it.
#[derive(Default)]
struct ZeroSearch {
    /// How much of [`ZERO`] stands at the end of what was written.
    matched: usize,
    found: bool,
}

impl Write for ZeroSearch {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        for byte in bytes {
            self.matched = match (ZERO.get(self.matched), byte) {
                (Some(expected), byte) if expected == byte => self.matched + 1,
                (_, b'\\') => 1,
                _ => 0,
            };
            if self.matched == ZERO.len() {
                self.found = true;
                return Err(std::io::Error::other("found"));
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The value with U+FFFD, the sign for a character that is missing, in the place of every character U+0000, in the names
/// of its members too. The database keeps no such character, in a text or in JSON, and what was paid for must not be
/// lost for one.
#[must_use]
pub fn without_zero_characters<T: Serialize + DeserializeOwned>(value: T) -> T {
    let mut search = ZeroSearch::default();
    let _ = serde_json::to_writer(&mut search, &value);
    if !search.found {
        return value;
    }
    let written = serde_json::to_value(&value).map(without_zeros);
    written.and_then(serde_json::from_value).unwrap_or(value)
}

fn without_zeros(value: Value) -> Value {
    let plain = |text: String| text.replace('\0', "\u{fffd}");
    match value {
        Value::String(text) => Value::String(plain(text)),
        Value::Array(items) => items.into_iter().map(without_zeros).collect(),
        Value::Object(members) => {
            let members = members.into_iter();
            let members = members.map(|(name, value)| (plain(name), without_zeros(value)));
            Value::Object(members.collect())
        }
        other => other,
    }
}

/// The same error without the sentence for a person, where the contract lets only the log speak. The sentence is kept
/// in the log, so nothing is lost for whoever looks into it. A log that already is that sentence stays as it is.
#[must_use]
pub fn log_only(mut error: CallError) -> CallError {
    if let Some(sentence) = error.person.take()
        && sentence != error.log
    {
        error.log = format!("{} (it said to a person: {sentence})", error.log);
    }
    error
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_result_is_measured_as_json() {
        let text = "a".repeat(98);
        assert_eq!(within_size(&text, 100), Ok(()));
        let refused = within_size(&format!("{text}a"), 100).expect_err("101 bytes");
        assert_eq!(
            (refused.kind, &*refused.code),
            (Failure::Permanent, "too_large")
        );
    }

    #[test]
    fn the_largest_result_is_sixteen_megabytes() {
        assert_eq!(LARGEST_RESULT, 16_777_216);
    }

    #[test]
    fn a_zero_character_becomes_the_sign_for_a_missing_one() {
        let kept = json!({ "a\0": ["b\0c", 1, null], "written": "\\u0000" });
        let plain = json!({ "a\u{fffd}": ["b\u{fffd}c", 1, null], "written": "\\u0000" });
        assert_eq!(without_zero_characters(kept), plain);
        assert_eq!(without_zero_characters(plain.clone()), plain);
        assert_eq!(without_zero_characters("\\\0".to_owned()), "\\\u{fffd}");
    }

    #[test]
    fn a_zero_character_is_found_however_the_json_is_cut() {
        for (written, is_there) in [
            (vec!["{\"a\":\"\\u00", "00\"}"], true),
            (vec!["\\u0", "\\u0000"], true),
            (vec!["\\u000", "1\\u00", "02"], false),
        ] {
            let mut search = ZeroSearch::default();
            let is_whole = written
                .iter()
                .all(|piece| search.write_all(piece.as_bytes()).is_ok());
            assert_eq!(
                (search.found, !is_whole),
                (is_there, is_there),
                "{written:?}"
            );
        }
    }

    #[test]
    fn a_sentence_for_a_person_moves_into_the_log() {
        let error = CallError::retry("busy", "the supplier said 503").person("Try again later.");
        let kept = log_only(error);
        assert_eq!(kept.person, None);
        assert_eq!(
            kept.log,
            "the supplier said 503 (it said to a person: Try again later.)"
        );
        assert_eq!(kept.kind, Failure::Retry);
    }

    #[test]
    fn a_sentence_that_is_the_log_is_not_written_twice() {
        let sentence = "Seed keyword: use at most 700 characters.";
        let kept = log_only(CallError::permanent("invalid_input", sentence).person(sentence));
        assert_eq!((kept.log.as_str(), kept.person), (sentence, None));
    }
}
