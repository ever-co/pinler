// SPDX-License-Identifier: Apache-2.0
//! The calls to Google and what its refusals mean.
//!
//! Reading costs nothing, so a failure on the side of Google is worth another try. Google also says with the status 403
//! that a limit is reached, and only the reason in the answer tells it from an account that may not read (its list of
//! errors at `developers.google.com/webmaster-tools/v1/errors`, read on 2026-12-24).

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::outbound::{
    CallOptions, HttpAnswer, HttpRequest, Outbound, OutboundError,
};
use ever_pinler_supplier_evidence::values::{list, object, rows, text};
use ever_pinler_supplier_evidence::{TIMEOUT_MS, limits, read_object};
use serde_json::{Map, Value};
use url::Url;

pub(crate) type Row = Map<String, Value>;

/// The end of every reason that stands for a limit, such as `userRateLimitExceeded`, and the one with a name of its own.
const LIMITS: [&str; 2] = ["LimitExceeded", "quotaExceeded"];

/// Whether a refusal of the request itself refuses the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// A token was asked for. Google answers 400 when the sign-in has ended or was taken back.
    Token,
    /// Figures were asked for.
    Figures,
}

/// Reads an address of this program.
pub(crate) fn address(written: &str) -> Answer<Url> {
    Url::parse(written).map_err(|error| CallError::permanent("invalid_address", error.to_string()))
}

/// Why Google refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// The sign-in has ended, or was taken back.
    SignIn,
    /// The account may not read what was asked for.
    NotAllowed,
    /// A limit is reached.
    Limit,
    /// Google itself failed.
    Busy,
    /// The request does not fit.
    Wrong,
}

/// An answer without success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) status: u16,
    pub(crate) why: Why,
    /// The seconds Google asks to wait.
    pub(crate) wait: Option<u64>,
}

impl Refused {
    fn of(asked: Asked, answer: &HttpAnswer) -> Self {
        let status = answer.status;
        let why = match (status, asked) {
            (401, _) | (400, Asked::Token) => Why::SignIn,
            (403, _) if names_a_limit(&answer.body.0) => Why::Limit,
            (402 | 403, _) => Why::NotAllowed,
            (429, _) => Why::Limit,
            (408 | 425 | 500..=599, _) => Why::Busy,
            _ => Why::Wrong,
        };
        let wait = answer.header("retry-after");
        let wait = wait.and_then(|wait| wait.trim().parse().ok());
        Self { status, why, wait }
    }
}

/// Why there is nothing to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failed {
    /// No answer came.
    NotAnswered(OutboundError),
    Refused(Refused),
    /// The answer is not what Google answers.
    Unreadable(CallError),
}

impl Failed {
    /// The failure of a run. It never repeats what Google said.
    pub(crate) fn of_run(self, source: &str) -> CallError {
        let Refused { status, why, wait } = match self {
            Self::NotAnswered(error) => return error.into(),
            Self::Unreadable(error) => return error,
            Self::Refused(refused) => refused,
        };
        let log =
            format!("{source} returned HTTP {status}. Verify the connection, quota and input.");
        match why {
            Why::SignIn | Why::NotAllowed => CallError::halt("account_refused", log),
            Why::Wrong => CallError::permanent("refused", log),
            Why::Limit | Why::Busy => {
                let busy = CallError::retry("supplier_busy", log);
                match wait {
                    Some(seconds) => busy.wait(seconds),
                    None => busy,
                }
            }
        }
    }
}

/// Sends a request and reads the object it answers. `source` is what a failure calls the part of Google that was asked.
pub(crate) async fn ask(
    http: &dyn Outbound,
    source: &str,
    asked: Asked,
    request: HttpRequest,
) -> Result<Row, Failed> {
    ask_within(http, source, asked, request, limits(TIMEOUT_MS)).await
}

/// The same with limits of its own.
pub(crate) async fn ask_within(
    http: &dyn Outbound,
    source: &str,
    asked: Asked,
    request: HttpRequest,
    options: CallOptions,
) -> Result<Row, Failed> {
    let answer = http.send(request.options(options)).await;
    let answer = answer.map_err(Failed::NotAnswered)?;
    if !answer.is_success() {
        return Err(Failed::Refused(Refused::of(asked, &answer)));
    }
    read_object(source, &answer.body.0).map_err(Failed::Unreadable)
}

/// Whether the reason of a refusal is a limit.
fn names_a_limit(body: &[u8]) -> bool {
    let answer = read_object("Google", body).unwrap_or_default();
    let error = object(answer.get("error"));
    let mut reasons = rows(error.get("errors")).map(|one| text(one.get("reason")));
    let is_limit = |reason: &str| LIMITS.iter().any(|end| reason.ends_with(end));
    reasons.any(is_limit)
}

/// What stands at a place of a list.
pub(crate) fn at(value: Option<&Value>, place: usize) -> Option<&Value> {
    list(value)?.get(place)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use ever_pinler_plugin_api::outbound::Bytes;
    use serde_json::json;

    use super::*;

    fn end(status: u16, asked: Asked, body: &Value, wait: Option<&str>) -> CallError {
        let headers = wait.map(|wait| ("retry-after".to_owned(), wait.to_owned()));
        let answer = HttpAnswer {
            status,
            url: address("https://www.googleapis.com/").expect("an address"),
            headers: headers.into_iter().collect(),
            body: Bytes(body.to_string().into_bytes()),
        };
        Failed::Refused(Refused::of(asked, &answer)).of_run("Google reporting")
    }

    fn because(reason: &str) -> Value {
        json!({ "error": { "code": 403, "errors": [{ "reason": reason, "message": "made-up-token" }] } })
    }

    #[test]
    fn a_limit_is_no_refusal_of_the_account() {
        for reason in [
            "quotaExceeded",
            "rateLimitExceeded",
            "userRateLimitExceeded",
        ] {
            let busy = end(403, Asked::Figures, &because(reason), None);
            assert_eq!(busy.kind, Failure::Retry, "{reason}");
        }
        for reason in [
            "forbidden",
            "insufficientPermissions",
            "accessNotConfigured",
            "",
        ] {
            let halted = end(403, Asked::Figures, &because(reason), None);
            assert_eq!(halted.kind, Failure::Halt, "{reason}");
        }
        let halted = end(403, Asked::Figures, &json!("no object"), None);
        assert_eq!(halted.kind, Failure::Halt);
    }

    #[test]
    fn a_sign_in_that_ended_halts_the_connection() {
        let ended = json!({ "error": "invalid_grant", "error_description": "made-up-token" });
        assert_eq!(end(400, Asked::Token, &ended, None).kind, Failure::Halt);
        assert_eq!(end(401, Asked::Token, &ended, None).kind, Failure::Halt);
        assert_eq!(end(401, Asked::Figures, &ended, None).kind, Failure::Halt);
        let wrong = end(400, Asked::Figures, &ended, None);
        assert_eq!(wrong.kind, Failure::Permanent);
        assert_eq!(
            wrong.log,
            "Google reporting returned HTTP 400. Verify the connection, quota and input."
        );
    }

    #[test]
    fn a_failure_of_google_is_worth_another_try() {
        for status in [408, 429, 500, 502, 503, 504] {
            let busy = end(status, Asked::Figures, &json!({}), Some(" 30 "));
            assert_eq!((busy.kind, busy.wait_seconds), (Failure::Retry, Some(30)));
        }
        let busy = end(503, Asked::Token, &json!({}), Some("soon"));
        assert_eq!((busy.kind, busy.wait_seconds), (Failure::Retry, None));
        assert_eq!(
            end(404, Asked::Figures, &json!({}), None).kind,
            Failure::Permanent
        );
    }
}
