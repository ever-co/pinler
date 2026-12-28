// SPDX-License-Identifier: Apache-2.0
//! Why the server gave no answer, in the kinds of a model and in sentences a person can act on.

use ever_pinler_core::contract::CallError;
use ever_pinler_model_api::ModelError;
use ever_pinler_plugin_api::outbound::{HttpAnswer, OutboundError, Reason};
use serde_json::Value;

/// The server refused the key.
pub const KEY_REFUSED: &str =
    "The model server refused the API key. Check the key in the writing model settings.";
/// The server does not know the model.
pub const UNKNOWN_MODEL: &str = "The model server does not know this model. Check the model name in the writing model settings.";
/// The key is over its limit.
pub const RATE_LIMITED: &str =
    "The model server is over its rate limit for this key. Try again in a few minutes.";
/// The answer took longer than the call may wait. The model was asked, so nobody knows here whether the account paid.
pub const TOO_SLOW: &str = "The model server took too long to answer. Check the usage of your account there before you ask again.";
/// The connection was lost after the model was asked.
pub const LOST: &str = "The connection to the model server ended before the whole answer was here. Check the usage of your account there before you ask again.";
/// The server could not be reached.
pub const NOT_REACHED: &str = "Pinler could not reach the model server. Check its address in the writing model settings, then try again.";
/// The address is no web address.
pub const NO_ADDRESS: &str =
    "The address of the model server is not a web address. Check it in the writing model settings.";
/// An address outside this computer that is not secure.
pub const NOT_SECURE: &str = "A model server outside this computer needs an https address. Check it in the writing model settings.";
/// The server refused the request.
pub const REJECTED: &str =
    "The model server rejected the request. Check the model name in the writing model settings.";
/// The server failed on its side.
pub const BUSY: &str = "The model server could not answer right now. Try again later.";
/// The server answered something that is no answer.
pub const NO_ANSWER: &str = "The model server could not answer.";
/// The model declined to answer.
pub const DECLINED: &str = "The model declined to answer.";

/// The most characters of what the server said that the log keeps.
const LOGGED: usize = 300;

fn logged(text: &str) -> String {
    text.chars().take(LOGGED).collect()
}

fn failure(kind: ModelError, log: String, sentence: &str) -> CallError {
    kind.error(log).person(sentence)
}

/// An answer whose body is no answer.
pub(crate) fn invalid(log: impl Into<String>) -> CallError {
    failure(ModelError::InvalidAnswer, log.into(), NO_ANSWER)
}

/// A request this plugin cannot write.
pub(crate) fn rejected(log: impl Into<String>) -> CallError {
    failure(ModelError::Refused, log.into(), REJECTED)
}

/// An answer that ended in the middle.
pub(crate) fn cut(log: impl Into<String>) -> CallError {
    failure(ModelError::InvalidAnswer, log.into(), LOST)
}

/// The model declined to write.
pub(crate) fn declined() -> CallError {
    let log = "the server filtered the answer".to_owned();
    failure(ModelError::Refused, log, DECLINED)
}

/// An account without a usable address.
pub(crate) fn no_address(log: impl Into<String>) -> CallError {
    failure(ModelError::NotConfigured, log.into(), NO_ADDRESS)
}

/// An account whose address outside this computer is not secure.
pub(crate) fn not_secure(log: impl Into<String>) -> CallError {
    failure(ModelError::NotConfigured, log.into(), NOT_SECURE)
}

/// A call that got no answer.
pub(crate) fn unreached(error: &OutboundError) -> CallError {
    let log = logged(&error.log);
    match error.reason {
        Reason::TimedOut => failure(ModelError::Unavailable, log, TOO_SLOW),
        // The request may have arrived.
        Reason::ConnectionClosed | Reason::Other => failure(ModelError::Unavailable, log, LOST),
        Reason::TooLarge | Reason::RedirectRefused | Reason::TooManyRedirects => {
            failure(ModelError::InvalidAnswer, log, NO_ANSWER)
        }
        Reason::HostNotGranted
        | Reason::AddressNotPublic
        | Reason::PortNotAllowed
        | Reason::SchemeNotAllowed
        | Reason::RequestNotValid
        | Reason::NameNotFound => failure(ModelError::NotConfigured, log, NOT_REACHED),
        _ => failure(ModelError::Unavailable, log, NOT_REACHED),
    }
}

/// What the server said about its error, wherever it put it.
fn said(answer: &HttpAnswer) -> String {
    let body: Value = serde_json::from_slice(&answer.body.0).unwrap_or(Value::Null);
    let error = body.get("error").unwrap_or(&body);
    let message = error.get("message").and_then(Value::as_str);
    let text = message.or_else(|| error.as_str());
    let text = text.map_or_else(|| answer.text().into_owned(), str::to_owned);
    logged(&format!("status {}: {text}", answer.status))
}

/// The wait a refusal over a limit names, in seconds.
fn wait_of(answer: &HttpAnswer) -> Option<u64> {
    answer.header("retry-after")?.trim().parse().ok()
}

/// An answer with a status that is no success.
pub(crate) fn refused(answer: &HttpAnswer) -> CallError {
    let log = said(answer);
    match answer.status {
        401 | 403 => failure(ModelError::NotConfigured, log, KEY_REFUSED),
        404 => failure(ModelError::Refused, log, UNKNOWN_MODEL),
        429 => {
            let limited = failure(ModelError::LimitReached, log, RATE_LIMITED);
            match wait_of(answer) {
                Some(seconds) => limited.wait(seconds),
                None => limited,
            }
        }
        408 | 409 | 425 | 500..=599 => failure(ModelError::Unavailable, log, BUSY),
        _ => failure(ModelError::Refused, log, REJECTED),
    }
}

/// An error the server sent inside a stream.
pub(crate) fn sent(error: &Value) -> CallError {
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let log = logged(&format!("in the stream: {message}"));
    let code = error.get("code").and_then(Value::as_u64);
    match code {
        Some(429) => failure(ModelError::LimitReached, log, RATE_LIMITED),
        Some(401 | 403) => failure(ModelError::NotConfigured, log, KEY_REFUSED),
        Some(400 | 404 | 422) => failure(ModelError::Refused, log, REJECTED),
        _ => failure(ModelError::Unavailable, log, BUSY),
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::outbound::Bytes;
    use serde_json::json;
    use url::Url;

    use super::*;

    fn answer(status: u16, headers: &[(&str, &str)], body: &str) -> HttpAnswer {
        HttpAnswer {
            status,
            url: Url::parse("http://localhost:11434/v1/chat/completions").expect("an address"),
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: Bytes(body.as_bytes().to_vec()),
        }
    }

    #[test]
    fn each_status_is_a_kind_with_a_sentence() {
        let cases = [
            (401, ModelError::NotConfigured, KEY_REFUSED),
            (403, ModelError::NotConfigured, KEY_REFUSED),
            (404, ModelError::Refused, UNKNOWN_MODEL),
            (400, ModelError::Refused, REJECTED),
            (422, ModelError::Refused, REJECTED),
            (500, ModelError::Unavailable, BUSY),
            (503, ModelError::Unavailable, BUSY),
        ];
        for (status, kind, sentence) in cases {
            let body = r#"{"error":{"message":"made up","type":"some_error"}}"#;
            let error = refused(&answer(status, &[], body));
            assert_eq!(ModelError::of(&error), Some(kind), "{status}");
            assert_eq!(error.person.as_deref(), Some(sentence), "{status}");
            assert!(error.log.contains("made up"), "{}", error.log);
        }
        let plain = refused(&answer(
            404,
            &[],
            r#"{"error":"model 'made-up' not found"}"#,
        ));
        assert!(
            plain.log.contains("model 'made-up' not found"),
            "{}",
            plain.log
        );
        let limited = refused(&answer(429, &[("retry-after", "30")], "slow down"));
        assert_eq!(limited.wait_seconds, Some(30));
        assert!(limited.log.contains("slow down"), "{}", limited.log);
    }

    #[test]
    fn a_call_without_an_answer_says_where_to_look() {
        let away = unreached(&OutboundError::new(Reason::ConnectionRefused, "made up"));
        assert_eq!(ModelError::of(&away), Some(ModelError::Unavailable));
        assert_eq!(away.person.as_deref(), Some(NOT_REACHED));
        let closed = unreached(&OutboundError::new(Reason::AddressNotPublic, "made up"));
        assert_eq!(ModelError::of(&closed), Some(ModelError::NotConfigured));
        let late = unreached(&OutboundError::new(Reason::TimedOut, "made up"));
        assert_eq!(late.person.as_deref(), Some(TOO_SLOW));
        for reason in [Reason::ConnectionClosed, Reason::Other] {
            let lost = unreached(&OutboundError::new(reason, "made up"));
            assert_eq!(ModelError::of(&lost), Some(ModelError::Unavailable));
            assert_eq!(lost.person.as_deref(), Some(LOST), "{reason:?}");
        }
    }

    #[test]
    fn an_error_inside_a_stream_is_named_by_its_code() {
        let limited = sent(&json!({ "message": "slow down", "code": 429 }));
        assert_eq!(ModelError::of(&limited), Some(ModelError::LimitReached));
        let other = sent(&json!({ "message": "the server stopped" }));
        assert_eq!(ModelError::of(&other), Some(ModelError::Unavailable));
    }
}
