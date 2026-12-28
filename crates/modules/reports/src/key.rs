// SPDX-License-Identifier: Apache-2.0
//! The key of a group and the time of a piece of evidence, written as the old reports wrote them, so that a key or a
//! time a client kept still names the same thing.

use sha2::{Digest, Sha256};
use time::{OffsetDateTime, UtcOffset};

const HEX: &[u8; 16] = b"0123456789abcdef";

/// The key of the group of a question and an engine: SHA-256, in small hexadecimal letters, of the text PostgreSQL
/// writes for the JSON array of the two.
pub(crate) fn group_key(question: &str, engine: Option<&str>) -> String {
    let digest = Sha256::digest(array_text(question, engine).as_bytes());
    let mut key = String::with_capacity(64);
    for byte in digest {
        key.push(char::from(HEX[usize::from(byte >> 4)]));
        key.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    key
}

/// Whether a text can be the key of a group: 64 small hexadecimal letters.
pub(crate) fn is_group_key(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| HEX.contains(&byte))
}

/// `["question", "engine"]`, or `["question", null]`, with a space after the comma.
fn array_text(question: &str, engine: Option<&str>) -> String {
    let mut text = String::from("[");
    quoted(&mut text, question);
    text.push_str(", ");
    match engine {
        Some(engine) => quoted(&mut text, engine),
        None => text.push_str("null"),
    }
    text.push(']');
    text
}

/// A JSON string: quotes and backslashes escaped, the five usual control signs by letter, the other control signs as
/// `\u00xx`, every other sign as it is.
fn quoted(into: &mut String, text: &str) {
    into.push('"');
    for sign in text.chars() {
        match sign {
            '"' => into.push_str("\\\""),
            '\\' => into.push_str("\\\\"),
            '\u{8}' => into.push_str("\\b"),
            '\u{c}' => into.push_str("\\f"),
            '\n' => into.push_str("\\n"),
            '\r' => into.push_str("\\r"),
            '\t' => into.push_str("\\t"),
            control if control < ' ' => {
                let code = u32::from(control);
                into.push_str("\\u00");
                for half in [code >> 4, code & 0x0f] {
                    let at = usize::try_from(half).unwrap_or_default();
                    into.push(char::from(HEX[at]));
                }
            }
            other => into.push(other),
        }
    }
    into.push('"');
}

/// A time as PostgreSQL writes one in JSON in UTC: to the microsecond without trailing zeros, no fraction for a whole
/// second, and `+00:00`.
pub(crate) fn postgres_time(at: OffsetDateTime) -> String {
    let at = at.to_offset(UtcOffset::UTC);
    let (year, month, day) = (at.year(), u8::from(at.month()), at.day());
    let (hour, minute, second) = (at.hour(), at.minute(), at.second());
    let mut text = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}");
    let micros = at.microsecond();
    if micros > 0 {
        let fraction = format!("{micros:06}");
        text.push('.');
        text.push_str(fraction.trim_end_matches('0'));
    }
    text.push_str("+00:00");
    text
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn keys_are_the_ones_postgresql_computed() {
        let cases = [
            (
                "Where to buy oat milk?",
                None,
                "4485731c4ad7a525dce3553c9a46e151ade2c26f0cb7b17055df9e920a3f58c4",
            ),
            (
                "Where to buy oat milk?",
                Some("chat"),
                "2abdda8a2d76ca623a9be2a08fe0a041bb2b8401f0d0e46c2335199193127185",
            ),
            (
                "Say \"hi\" \\ back",
                Some("e"),
                "c8ec73b22b5f818098a73061169c29aa6550f1f0fc950087f0b5e2ad883c8c8b",
            ),
            (
                "tab\there\nnew\rline\u{8}back\u{c}form",
                None,
                "80c3e28dfe1d7c76a96c1fb831b2893990eb3a46d3c3fcfdabcee18e5003841e",
            ),
            (
                "bell\u{7} unit\u{1f} del\u{7f}",
                None,
                "a43dc0d921f18db9c57c274fba409d0835441e5b26b3f98b659f322b2c6b46f8",
            ),
            (
                "emoji \u{2615} and \u{fc}",
                Some("moteur \u{e9}"),
                "a38a9be6387f8d43372c4d2b0e7bb0364a52409f9f55282b9321ed4ef10a41ba",
            ),
        ];
        for (question, engine, key) in cases {
            assert_eq!(group_key(question, engine), key, "{question:?}");
            assert!(is_group_key(key));
        }
    }

    #[test]
    fn the_300_recorded_keys_are_computed_again() {
        let recorded = include_str!("../../../../tests/golden/reports/group-keys.json");
        let recorded: serde_json::Value =
            serde_json::from_str(recorded).expect("the recorded keys");
        let cases = recorded["cases"].as_array().expect("cases");
        assert_eq!(cases.len(), 300);
        for case in cases {
            let group = &case["input"][0];
            let question = group["question"].as_str().expect("a question");
            let key = group_key(question, group["engine"].as_str());
            assert_eq!(key, case["output"].as_str().expect("a key"), "{question:?}");
        }
    }

    #[test]
    fn a_key_is_64_small_hexadecimal_letters() {
        let key = "a".repeat(64);
        assert!(is_group_key(&key));
        for wrong in [
            "",
            "A".repeat(64).as_str(),
            &"a".repeat(63),
            &"a".repeat(65),
            &format!("{}g", "a".repeat(63)),
        ] {
            assert!(!is_group_key(wrong), "{wrong}");
        }
    }

    #[test]
    fn times_read_as_postgresql_wrote_them() {
        let cases = [
            (
                datetime!(2026-03-02 09:00:00.1234 UTC),
                "2026-03-02T09:00:00.1234+00:00",
            ),
            (
                datetime!(2026-03-02 09:00:00 UTC),
                "2026-03-02T09:00:00+00:00",
            ),
            (
                datetime!(2026-03-02 09:00:00.000001 UTC),
                "2026-03-02T09:00:00.000001+00:00",
            ),
            (
                datetime!(2026-03-02 10:00:00.5 +01:00),
                "2026-03-02T09:00:00.5+00:00",
            ),
        ];
        for (at, text) in cases {
            assert_eq!(postgres_time(at), text);
        }
    }
}
