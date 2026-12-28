// SPDX-License-Identifier: Apache-2.0
//! What every interface reads the same way.

/// An address of the web: http or https with something after it.
pub(crate) fn is_web(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty())
}

/// Why a reply is not in the documented form. The reader's own sentence can show a value of the reply, so only the place
/// is kept for the log.
pub(crate) fn unreadable(error: &serde_json::Error) -> String {
    let (line, column) = (error.line(), error.column());
    format!("the reply cannot be read at line {line}, column {column}")
}

/// US dollars in millionths, for an amount of at least zero.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cost of at least zero, rounded to whole millionths"
)]
pub(crate) fn micros_of(dollars: f64) -> Option<u64> {
    let fits = dollars.is_finite() && dollars >= 0.0;
    fits.then(|| (dollars * 1_000_000.0).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_that_cannot_be_read_is_logged_without_its_words() {
        let reply = br#""made-up-key""#;
        let error = serde_json::from_slice::<u8>(reply).expect_err("a text is no number");
        assert!(error.to_string().contains("made-up-key"), "{error}");
        let log = unreadable(&error);
        assert_eq!(log, "the reply cannot be read at line 1, column 13");
    }
}
