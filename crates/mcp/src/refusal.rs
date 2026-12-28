// SPDX-License-Identifier: Apache-2.0
//! What an agent reads of an answer of the API, in the two styles of the old server.

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use ever_pinler_plugin_api::tool::RefusalStyle;
use serde_json::Value;

use crate::answer::{failure, success};
use crate::call::bytes_of;
use crate::printed::printed;

/// The wait of the tool passed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OutOfTime;

/// The longest reason of a refusal, in letters.
const LONGEST_REASON: usize = 500;

/// The answer of a call whose task stopped: it reads as a connection the API closed.
pub(crate) fn stopped() -> Response {
    StatusCode::BAD_GATEWAY.into_response()
}

/// The result of an answer of the API.
pub(crate) async fn read(style: RefusalStyle, answer: Response) -> Value {
    let status = answer.status();
    let retry = answer.headers().get(header::RETRY_AFTER).cloned();
    let retry = retry.and_then(|value| value.to_str().ok().map(str::to_owned));
    let bytes = bytes_of(answer).await;
    let parsed = serde_json::from_slice::<Value>(&bytes);
    if status.is_redirection() {
        return failure("fetch failed");
    }
    if status.is_success() {
        return match (printed(&bytes), style) {
            (Some(text), _) => success(&text),
            (None, RefusalStyle::Message) => success("null"),
            (None, RefusalStyle::Api) => failure(&not_json(&bytes)),
        };
    }
    let body = parsed.ok();
    let words = match style {
        RefusalStyle::Api => in_the_research_words(status, body.as_ref()),
        RefusalStyle::Message => in_its_own_words(status, body.as_ref(), retry.as_deref()),
    };
    failure(&words)
}

fn in_the_research_words(status: StatusCode, body: Option<&Value>) -> String {
    let code = status.as_u16();
    let reason = body.and_then(|body| body.get("message")).map(reason_of);
    match reason.filter(|reason| !reason.is_empty()) {
        Some(reason) => format!("Research API returned HTTP {code}: {reason}"),
        None => format!("Research API returned HTTP {code}. Check the project, input and access."),
    }
}

/// A sentence, or the sentences of a list, each trimmed, the empty ones left out.
fn reason_of(message: &Value) -> String {
    let texts = match message {
        Value::String(text) => vec![text.as_str()],
        Value::Array(entries) => entries.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let texts = texts
        .into_iter()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let joined = texts.collect::<Vec<_>>().join(" ");
    joined.chars().take(LONGEST_REASON).collect()
}

fn in_its_own_words(status: StatusCode, body: Option<&Value>, retry: Option<&str>) -> String {
    let message = body
        .and_then(|body| body.get("message"))
        .and_then(Value::as_str);
    let code = status.as_u16();
    let words = message.map_or_else(
        || format!("The free tool returned HTTP {code}."),
        str::to_owned,
    );
    match retry {
        Some(seconds) => format!("{words} Retry after {seconds} seconds."),
        None => words,
    }
}

/// The words of the old server for an answer that is no JSON.
fn not_json(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let Some(first) = text.trim_start().chars().next() else {
        return "Unexpected end of JSON input".to_owned();
    };
    format!("Unexpected token '{first}', \"{text}\" is not valid JSON")
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use serde_json::{Value, json};

    use super::in_the_research_words;

    fn refusal(status: u16, text: &str) -> String {
        let body = serde_json::from_str::<Value>(text).ok();
        let status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
        in_the_research_words(status, body.as_ref())
    }

    #[test]
    fn a_refusal_carries_the_sentence_the_api_wrote() {
        let body = json!({ "statusCode": 409, "message": "Shortlist this prospect first.", "error": "Conflict" });
        let expected = "Research API returned HTTP 409: Shortlist this prospect first.";
        assert_eq!(refusal(409, &body.to_string()), expected);
    }

    #[test]
    fn every_validation_message_is_kept_in_order() {
        let body = json!({ "statusCode": 400, "message": ["name must be shorter", " ", "domain must be a host"] });
        let expected = "Research API returned HTTP 400: name must be shorter domain must be a host";
        assert_eq!(refusal(400, &body.to_string()), expected);
    }

    #[test]
    fn a_body_without_a_written_reason_falls_back_to_the_generic_hint() {
        let fallback = "Research API returned HTTP 502. Check the project, input and access.";
        let nested = json!({ "message": { "nested": true } }).to_string();
        for text in ["<html>Bad gateway</html>", "", "null", nested.as_str()] {
            assert_eq!(refusal(502, text), fallback, "{text}");
        }
    }

    #[test]
    fn a_long_reason_is_cut_to_500_characters() {
        let body = json!({ "message": "a".repeat(900) }).to_string();
        let words = refusal(400, &body);
        let reason = words
            .strip_prefix("Research API returned HTTP 400: ")
            .unwrap_or_default();
        assert_eq!(reason.chars().count(), 500);
    }
}
