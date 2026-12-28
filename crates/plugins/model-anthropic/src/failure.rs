// SPDX-License-Identifier: Apache-2.0
//! Why Claude gave no answer, in the kinds of a model and in the sentences the old writing model said. Its sentences that
//! named an article are said here of any answer, as the chat and the writers share them.

use ever_pinler_core::contract::CallError;
use ever_pinler_model_api::ModelError;
use ever_pinler_plugin_api::outbound::{HttpAnswer, OutboundError, Reason};
use serde::Deserialize;

/// The service refused the key.
pub const KEY_REFUSED: &str =
    "Claude refused the API key. Check the key in the writing model settings.";
/// The service does not know the model.
pub const UNKNOWN_MODEL: &str =
    "Claude does not know this model. Check the model name in the writing model settings.";
/// The key is over its limit.
pub const RATE_LIMITED: &str =
    "Claude is over its rate limit for this key. Try again in a few minutes.";
/// The answer took longer than the call may wait. The model was asked, so nobody knows here whether the account paid.
pub const TOO_SLOW: &str = "Claude took too long to answer. Check the usage of your Anthropic account before you ask again.";
/// The connection was lost after the model was asked.
pub const LOST: &str = "The connection to Claude ended before the whole answer was here. Check the usage of your Anthropic account before you ask again.";
/// The service could not be reached.
pub const NOT_REACHED: &str = "Pinler could not reach Claude. Try again in a few minutes.";
/// The service refused the request.
pub const REJECTED: &str =
    "Claude rejected the request. Check the model name in the writing model settings.";
/// The service failed on its side.
pub const BUSY: &str = "Claude could not answer right now. Try again later.";
/// The service answered something that is no answer.
pub const NO_ANSWER: &str = "Claude could not answer.";
/// The model declined to answer.
pub const DECLINED: &str = "Claude declined to answer.";
/// The account of the key cannot pay.
pub const BILLING: &str = "The Anthropic account of this key cannot pay for the answer. Check its billing, then try again.";

/// The most characters of what the service said that the log keeps.
const LOGGED: usize = 300;

#[derive(Debug, Default, Deserialize)]
struct Said {
    #[serde(default)]
    error: Option<Error>,
}

#[derive(Debug, Default, Deserialize)]
struct Error {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    message: String,
}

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
    failure(
        ModelError::Refused,
        "the model declined to answer".to_owned(),
        DECLINED,
    )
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
        | Reason::SchemeNotAllowed => failure(ModelError::NotConfigured, log, NOT_REACHED),
        Reason::RequestNotValid => failure(ModelError::NotConfigured, log, KEY_REFUSED),
        _ => failure(ModelError::Unavailable, log, NOT_REACHED),
    }
}

/// The wait a refusal over a limit names, in seconds.
fn wait_of(answer: &HttpAnswer) -> Option<u64> {
    let said = answer.header("retry-after")?;
    said.trim().parse().ok()
}

/// An answer with a status that is no success.
pub(crate) fn refused(answer: &HttpAnswer) -> CallError {
    let said: Said = serde_json::from_slice(&answer.body.0).unwrap_or_default();
    let error = said.error.unwrap_or_default();
    let log = logged(&format!(
        "status {}: {} {}",
        answer.status, error.kind, error.message
    ));
    match answer.status {
        401 | 403 => failure(ModelError::NotConfigured, log, KEY_REFUSED),
        402 => failure(ModelError::NotConfigured, log, BILLING),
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

/// An error the service sent inside a stream, by its type.
pub(crate) fn sent(kind: &str, message: &str) -> CallError {
    let log = logged(&format!("in the stream: {kind} {message}"));
    match kind {
        "authentication_error" | "permission_error" => {
            failure(ModelError::NotConfigured, log, KEY_REFUSED)
        }
        "billing_error" => failure(ModelError::NotConfigured, log, BILLING),
        "not_found_error" => failure(ModelError::Refused, log, UNKNOWN_MODEL),
        "rate_limit_error" => failure(ModelError::LimitReached, log, RATE_LIMITED),
        "invalid_request_error" | "request_too_large" => {
            failure(ModelError::Refused, log, REJECTED)
        }
        _ => failure(ModelError::Unavailable, log, BUSY),
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::outbound::Bytes;
    use url::Url;

    use super::*;

    fn answer(status: u16, headers: &[(&str, &str)], body: &str) -> HttpAnswer {
        HttpAnswer {
            status,
            url: Url::parse("https://api.anthropic.com/v1/messages").expect("an address"),
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: Bytes(body.as_bytes().to_vec()),
        }
    }

    #[test]
    fn each_status_is_the_kind_and_the_sentence_of_the_old_writer() {
        let cases = [
            (401, ModelError::NotConfigured, KEY_REFUSED),
            (403, ModelError::NotConfigured, KEY_REFUSED),
            (402, ModelError::NotConfigured, BILLING),
            (404, ModelError::Refused, UNKNOWN_MODEL),
            (400, ModelError::Refused, REJECTED),
            (413, ModelError::Refused, REJECTED),
            (500, ModelError::Unavailable, BUSY),
            (529, ModelError::Unavailable, BUSY),
        ];
        for (status, kind, sentence) in cases {
            let body = r#"{"type":"error","error":{"type":"some_error","message":"made up"}}"#;
            let error = refused(&answer(status, &[], body));
            assert_eq!(ModelError::of(&error), Some(kind), "{status}");
            assert_eq!(error.person.as_deref(), Some(sentence), "{status}");
            assert!(error.log.contains("some_error made up"), "{}", error.log);
        }
        let limited = refused(&answer(429, &[("retry-after", "30")], "not JSON"));
        assert_eq!(ModelError::of(&limited), Some(ModelError::LimitReached));
        assert_eq!(limited.wait_seconds, Some(30));
        assert_eq!(limited.person.as_deref(), Some(RATE_LIMITED));
    }

    #[test]
    fn a_call_without_an_answer_says_why_in_the_old_words() {
        let late = unreached(&OutboundError::new(Reason::TimedOut, "made up"));
        assert_eq!(ModelError::of(&late), Some(ModelError::Unavailable));
        assert_eq!(late.person.as_deref(), Some(TOO_SLOW));
        for reason in [Reason::ConnectionClosed, Reason::Other] {
            let lost = unreached(&OutboundError::new(reason, "made up"));
            assert_eq!(ModelError::of(&lost), Some(ModelError::Unavailable));
            assert_eq!(lost.person.as_deref(), Some(LOST), "{reason:?}");
        }
        // Nothing was sent, so the person may ask again.
        let unsent = unreached(&OutboundError::new(Reason::ConnectionTimedOut, "made up"));
        assert_eq!(unsent.person.as_deref(), Some(NOT_REACHED));
        let away = unreached(&OutboundError::new(Reason::ConnectionRefused, "made up"));
        assert_eq!(away.person.as_deref(), Some(NOT_REACHED));
        let closed = unreached(&OutboundError::new(Reason::HostNotGranted, "made up"));
        assert_eq!(ModelError::of(&closed), Some(ModelError::NotConfigured));
        let large = unreached(&OutboundError::new(Reason::TooLarge, "made up"));
        assert_eq!(ModelError::of(&large), Some(ModelError::InvalidAnswer));
    }

    #[test]
    fn an_error_inside_a_stream_is_named_by_its_type() {
        let busy = sent("overloaded_error", "Overloaded");
        assert_eq!(ModelError::of(&busy), Some(ModelError::Unavailable));
        let limited = sent("rate_limit_error", "slow down");
        assert_eq!(ModelError::of(&limited), Some(ModelError::LimitReached));
        let key = sent("authentication_error", "invalid x-api-key");
        assert_eq!(key.person.as_deref(), Some(KEY_REFUSED));
    }
}
