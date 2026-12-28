// SPDX-License-Identifier: Apache-2.0
//! A call to a supplier that answers one JSON object.
//!
//! A failure names the supplier and the status, never what the supplier said, because that can repeat the key or the
//! request. No call is made twice here: every search is paid for when it arrives, whether its answer comes back or not.

use std::borrow::Cow;

use ever_pinler_core::contract::{Answer, CallError, Failure};
use ever_pinler_plugin_api::client::LARGEST_RESULT;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Outbound, Redirects};
use ever_pinler_plugin_api::plugin::Verified;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// How long a supplier may take, where it has no longer time of its own.
pub const TIMEOUT_MS: u64 = 90_000;
/// How long a supplier may take to say whether it knows a key.
pub const KEY_CHECK_TIMEOUT_MS: u64 = 15_000;

const ACCOUNT_REFUSED: &str = "account_refused";

/// The limits of a call to a supplier. An answer that leads to another address is refused, so a key goes nowhere else.
/// An answer larger than any result could not be kept.
#[must_use]
pub fn limits(timeout_ms: u64) -> CallOptions {
    CallOptions {
        timeout_ms,
        max_bytes: LARGEST_RESULT,
        redirects: Redirects::Refuse,
        ..CallOptions::default()
    }
}

/// Sends a request to `supplier` and reads the object it answers, within `timeout_ms`.
///
/// # Errors
///
/// When no answer comes, when its status is one of failure, or when it is no JSON object.
pub async fn json_object(
    http: &dyn Outbound,
    supplier: &str,
    request: HttpRequest,
    timeout_ms: u64,
) -> Answer<Map<String, Value>> {
    let answer = http.send(request.options(limits(timeout_ms))).await?;
    if !answer.is_success() {
        return Err(refused(supplier, &answer));
    }
    read_object(supplier, &answer.body.0)
}

/// The failure an answer without success stands for. The account cannot work until a person acts when the supplier
/// refuses the key or asks for money. A supplier that turned the request away may take it later. After any other failure
/// on its side nobody knows whether the search was done and paid for, so it is not sent again.
#[must_use]
pub fn refused(supplier: &str, answer: &HttpAnswer) -> CallError {
    let status = answer.status;
    let log = format!("{supplier} returned HTTP {status}. Verify the connection, quota and input.");
    failed(status, answer.header("retry-after"), log)
}

/// The same for a supplier with a sentence of its own. `retry_after` is the header of that name.
#[must_use]
pub fn failed(status: u16, retry_after: Option<&str>, log: impl Into<String>) -> CallError {
    match status {
        401..=403 => CallError::halt(ACCOUNT_REFUSED, log),
        425 | 429 | 503 | 529 => {
            let busy = CallError::retry("supplier_busy", log);
            let seconds = retry_after.and_then(|wait| wait.trim().parse().ok());
            match seconds {
                Some(seconds) => busy.wait(seconds),
                None => busy,
            }
        }
        408 | 500..=599 => CallError::outcome_unknown(log),
        _ => CallError::permanent("refused", log),
    }
}

/// What a check of the saved key found, by what the supplier answered to a question that costs nothing. `refusal` is the
/// sentence for the person whose key it did not take.
///
/// # Errors
///
/// When the supplier did not say whether it knows the key.
pub fn key_check(answer: Answer<Map<String, Value>>, refusal: &str) -> Answer<Verified> {
    match answer {
        Ok(_) => Ok(Verified::Works { note: None }),
        Err(error) if error.code == ACCOUNT_REFUSED => Ok(Verified::Refused {
            sentence: refusal.to_owned(),
        }),
        Err(error) => Err(error),
    }
}

/// A failure after a paid request of the same run was taken. Another try of the run would send that request again, and
/// pay for it again, so the failure is never worth one.
#[must_use]
pub fn already_paid(error: CallError) -> CallError {
    if error.kind != Failure::Retry {
        return error;
    }
    CallError {
        kind: Failure::Permanent,
        wait_seconds: None,
        ..error
    }
}

/// Reads the body of an answer that has to be a JSON object. The failure says where the reading ended, and none of the
/// words that stand there: a supplier may repeat the key.
///
/// # Errors
///
/// When it is no JSON object.
pub fn read_object(supplier: &str, body: &[u8]) -> Answer<Map<String, Value>> {
    read(supplier, "JSON object", body)
}

/// The same for a body that may be any JSON.
///
/// # Errors
///
/// When it is no JSON.
pub fn read_value(supplier: &str, body: &[u8]) -> Answer<Value> {
    read(supplier, "JSON", body)
}

fn read<T: DeserializeOwned>(supplier: &str, what: &str, body: &[u8]) -> Answer<T> {
    let text = String::from_utf8_lossy(body);
    let text = text.trim_start_matches('\u{feff}');
    let read =
        serde_json::from_str(text).or_else(|_| serde_json::from_str(&whole_characters(text)));
    read.map_err(|error| {
        let place = format!("line {}, column {}", error.line(), error.column());
        let log = format!("{supplier} returned no {what}: {place}");
        CallError::permanent("unreadable_answer", log)
    })
}

/// A supplier that cuts a text in the middle of an emoji writes one half of it, `\ud83d`. JSON allows that and no text
/// holds it, so the half becomes the sign for a character that is missing.
fn whole_characters(text: &str) -> Cow<'_, str> {
    if !text.contains("\\u") {
        return Cow::Borrowed(text);
    }
    let mut whole = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('\\') {
        let (before, escape) = rest.split_at(start);
        whole.push_str(before);
        let (kept, length) = match (half(escape), escape.get(6..).and_then(half)) {
            (Some(0xD800..=0xDBFF), Some(0xDC00..=0xDFFF)) => (escape.get(..12), 12),
            (Some(0xD800..=0xDFFF), _) => (Some("\\ufffd"), 6),
            _ => (escape.get(..2), 2),
        };
        whole.push_str(kept.unwrap_or(escape));
        rest = escape.get(length..).unwrap_or_default();
    }
    whole.push_str(rest);
    Cow::Owned(whole)
}

/// The number of an escape such as `\ud83d`.
fn half(escape: &str) -> Option<u16> {
    let digits = escape.strip_prefix("\\u")?.get(..4)?;
    u16::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::outbound::Bytes;
    use ever_pinler_plugin_api::testing::recorded::Recorded;
    use serde_json::json;
    use url::Url;

    use super::*;

    fn answer(status: u16, headers: &[(&str, &str)]) -> HttpAnswer {
        let headers = headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        HttpAnswer {
            status,
            url: Url::parse("https://api.example.com/").expect("a url"),
            headers: headers.collect(),
            body: Bytes(b"made-up-key was refused".to_vec()),
        }
    }

    #[test]
    fn a_failure_after_a_paid_request_is_worth_no_other_try() {
        let busy = refused("Example Search", &answer(429, &[("retry-after", "7")]));
        let ended = already_paid(busy.clone());
        assert_eq!((ended.kind, ended.wait_seconds), (Failure::Permanent, None));
        assert_eq!((ended.code, ended.log), (busy.code, busy.log));
        let halted = refused("Example Search", &answer(401, &[]));
        assert_eq!(already_paid(halted.clone()), halted);
    }

    #[test]
    fn a_failure_says_the_status_and_nothing_the_supplier_said() {
        let error = refused("Example Search", &answer(401, &[]));
        assert_eq!(error.kind, Failure::Halt);
        assert_eq!(
            error.log,
            "Example Search returned HTTP 401. Verify the connection, quota and input."
        );
        assert_eq!(
            refused("Example Search", &answer(404, &[])).kind,
            Failure::Permanent
        );
        assert_eq!(
            refused("Example Search", &answer(302, &[])).kind,
            Failure::Permanent
        );
    }

    #[test]
    fn a_key_is_told_apart_from_a_supplier_that_does_not_answer() {
        let check = |status| {
            let error = refused("Example Search", &answer(status, &[]));
            key_check(Err(error), "Save another key.")
        };
        let sentence = "Save another key.".to_owned();
        assert_eq!(check(401), Ok(Verified::Refused { sentence }));
        assert_eq!(check(503).expect_err("a failure").code, "supplier_busy");
        assert_eq!(check(500).expect_err("a failure").code, "outcome_unknown");
        let taken = key_check(Ok(Map::new()), "Save another key.");
        assert_eq!(taken, Ok(Verified::Works { note: None }));
    }

    #[test]
    fn a_busy_supplier_is_worth_another_try_after_the_time_it_names() {
        let busy = refused("Example Search", &answer(429, &[("retry-after", "30")]));
        assert_eq!((busy.kind, busy.wait_seconds), (Failure::Retry, Some(30)));
        for status in [425, 503, 529] {
            let down = refused(
                "Example Search",
                &answer(status, &[("retry-after", "soon")]),
            );
            assert_eq!((down.kind, down.wait_seconds), (Failure::Retry, None));
        }
    }

    #[test]
    fn a_failure_after_the_search_may_have_been_done_is_worth_no_other_try() {
        for status in [408, 500, 502, 504, 520] {
            let error = refused("Example Search", &answer(status, &[("retry-after", "30")]));
            let end = (error.code.as_ref(), error.kind, error.wait_seconds);
            let unknown = ("outcome_unknown", Failure::Permanent, None);
            assert_eq!(end, unknown, "{status}");
        }
    }

    #[test]
    fn an_answer_that_is_no_object_is_refused_without_its_words() {
        for body in ["", "[]", "null", "made-up-key", "{\"key\":\"made-up-key\""] {
            let error = read_object("Example Search", body.as_bytes()).expect_err("a refusal");
            assert_eq!(error.code, "unreadable_answer");
            assert!(!error.log.contains("made-up-key"), "{}", error.log);
        }
        let empty = read_object("Example Search", b"{}").expect("an object");
        assert!(empty.is_empty());
        let list = read_value("Example Search", b"[]").expect("any JSON");
        assert_eq!(list, json!([]));
        let error = read_value("Example Search", b"made-up-key").expect_err("a refusal");
        let log = "Example Search returned no JSON: line 1, column 1";
        assert_eq!(error.log, log);
    }

    #[test]
    fn half_an_emoji_costs_no_answer() {
        let body = br#"{"whole":"\ud83d\ude00","cut":"a\ud83d","turned":"\ude00b","written":"\\ud83d","line":"\n"}"#;
        let read = read_object("Example Search", body).expect("an object");
        let expected = json!({
            "whole": "\u{1f600}",
            "cut": "a\u{fffd}",
            "turned": "\u{fffd}b",
            "written": "\\ud83d",
            "line": "\n",
        });
        assert_eq!(Value::Object(read), expected);
    }

    #[tokio::test]
    async fn a_call_waits_as_long_as_it_says_and_follows_nobody() {
        let recorded = Recorded::from_files(&[r#"{"exchanges":[{"name":"a search",
            "request":{"url":"https://api.example.com/search"},"answer":{"json":{"found":1}}}]}"#]);
        let url = Url::parse("https://api.example.com/search").expect("a url");
        let read = json_object(&recorded, "Example Search", HttpRequest::get(url), 5_000).await;
        assert_eq!(read.expect("an object").get("found"), Some(&json!(1)));
        let asked = recorded.asked();
        let options = asked
            .first()
            .map(|request| &request.options)
            .expect("a request");
        assert_eq!(options.timeout_ms, 5_000);
        assert_eq!(options.redirects, Redirects::Refuse);
    }
}
