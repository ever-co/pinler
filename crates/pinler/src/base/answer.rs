// SPDX-License-Identifier: Apache-2.0
//! What the server answered, and what a refusal means for the person.

use serde_json::Value;

use super::failure::{Failure, Kind, Outcome};

/// The most characters of a sentence that are shown.
const LONGEST: usize = 600;

/// The body of an answer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Body {
    /// A document.
    Json(Value),
    /// Another kind of text, such as an image as SVG.
    Text(String),
    /// A document that is broken.
    Broken,
    /// Nothing.
    Empty,
}

/// One answer of the server.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Answer {
    /// The HTTP status.
    pub(crate) status: u16,
    /// The headers, with their names in small letters.
    pub(crate) headers: Vec<(String, String)>,
    /// The body.
    pub(crate) body: Body,
}

impl Answer {
    /// Reads a body by its kind. JSON that is broken stays a text, so whoever needs JSON says what is wrong.
    pub(crate) fn new(status: u16, headers: Vec<(String, String)>, text: String) -> Self {
        let mut answer = Self {
            status,
            headers,
            body: Body::Empty,
        };
        if text.is_empty() {
            return answer;
        }
        let kind = answer.header("content-type").unwrap_or_default();
        let is_json = kind.contains("json");
        answer.body = match (is_json, serde_json::from_str(&text)) {
            (true, Ok(document)) => Body::Json(document),
            (true, Err(_)) => Body::Broken,
            (false, _) => Body::Text(text),
        };
        answer
    }

    /// A header by its name in small letters.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(known, _)| known == name);
        found.map(|(_, value)| value.as_str())
    }

    /// Whether the server did what was asked.
    pub(crate) const fn is_success(&self) -> bool {
        self.status >= 200 && self.status < 300
    }

    /// The seconds the server asks to wait.
    pub(crate) fn retry_after(&self) -> Option<u64> {
        self.header("retry-after")?.trim().parse().ok()
    }

    /// The document of the answer. Anything else does not come from a Pinler server.
    pub(crate) fn json(self) -> Outcome<Value> {
        let status = self.status;
        match self.body {
            Body::Json(value) => Ok(value),
            Body::Text(_) | Body::Broken | Body::Empty => Err(not_pinler(status)),
        }
    }
}

/// A success that is no document, or a broken one.
pub(crate) fn not_pinler(status: u16) -> Failure {
    Failure::new(
        Kind::Server,
        "The server answered with something that is not an answer of Pinler.",
    )
    .next("Check the address of the server with `pinler whoami`, then try again.")
    .with("status", status)
}

/// Who sent the request that was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sender {
    /// Nobody: there was no key.
    Nobody,
    /// Somebody with a key.
    Key,
}

/// What an answer that is no success means.
pub(crate) fn refusal(answer: &Answer, sender: Sender) -> Failure {
    let said = said(&answer.body);
    let status = answer.status;
    let mut failure = match status {
        300..400 => moved(answer),
        401 => signed_out(sender),
        402 => Failure::new(
            Kind::Limit,
            sentence(said, "The server asks for a payment."),
        ),
        403 => refused(sentence(said, "The server refused this.")),
        404 => missing(said),
        409 => Failure::new(
            Kind::Refused,
            sentence(said, "This cannot be done in the present state."),
        ),
        413 => Failure::usage("What was sent is too large for the server."),
        422 => Failure::new(
            Kind::Run,
            sentence(said, "The check started and could not finish."),
        ),
        429 => too_often(answer, said),
        400..500 => Failure::usage(sentence(said, "The server refused the input.")),
        _ => broken(status, said),
    };
    failure = failure.with("status", status);
    if let Some(code) = member(&answer.body, "code").and_then(Value::as_str) {
        failure = failure.with("code", code);
    }
    for line in wrong_members(&answer.body) {
        failure = failure.next(line);
    }
    failure
}

fn member<'a>(body: &'a Body, name: &str) -> Option<&'a Value> {
    match body {
        Body::Json(value) => value.get(name),
        Body::Text(_) | Body::Broken | Body::Empty => None,
    }
}

/// The sentence of a refusal: one text, or several in a list.
fn said(body: &Body) -> Option<String> {
    let message = member(body, "message")?;
    let parts: Vec<&str> = match message {
        Value::String(text) => vec![text],
        Value::Array(several) => several.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let parts: Vec<&str> = parts
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let text = parts.join(" ");
    (!text.is_empty()).then(|| text.chars().take(LONGEST).collect())
}

fn sentence(said: Option<String>, otherwise: &str) -> String {
    said.unwrap_or_else(|| otherwise.to_owned())
}

/// What is wrong with single members of the request, as the new server lists it.
fn wrong_members(body: &Body) -> Vec<String> {
    let listed = member(body, "errors").and_then(Value::as_array);
    let lines = listed.into_iter().flatten().filter_map(|one| {
        let path = one.get("path")?.as_str()?;
        let message = one.get("message")?.as_str()?;
        Some(format!("{path}: {message}"))
    });
    lines.collect()
}

fn moved(answer: &Answer) -> Failure {
    let failure = Failure::new(
        Kind::Server,
        "The server sends this address elsewhere, and a key is never sent along.",
    );
    match answer.header("location") {
        Some(place) => failure.next(format!(
            "If you trust it, name the new address with `--server`: {place}"
        )),
        None => failure.next("Check the address of the server with `pinler whoami`."),
    }
}

fn signed_out(sender: Sender) -> Failure {
    match sender {
        Sender::Nobody => not_signed_in(),
        Sender::Key => Failure::new(Kind::SignedOut, "The server did not accept your key.").next(
            "The key may have ended or been revoked. Make a new one, then run `pinler login`.",
        ),
    }
}

/// There is no key for what was asked.
pub(crate) fn not_signed_in() -> Failure {
    Failure::new(Kind::SignedOut, "You are not signed in.")
        .next("Run `pinler login`, or set PINLER_API_KEY where no person can type.")
}

fn refused(message: String) -> Failure {
    let failure = Failure::new(Kind::Refused, message);
    if failure
        .message
        .contains("integration key does not have access")
    {
        return failure.next(
            "Integration keys read research, and with Research access they run it. For this, use a key the operator \
             of your installation provides, or do it in the web app.",
        );
    }
    if failure.message.starts_with("Sign up to ") {
        return failure.next(
            "Open Pinler in the browser and sign up, then make a key and run `pinler login`.",
        );
    }
    failure
}

fn missing(said: Option<String>) -> Failure {
    // The sentence of a server that knows no such address.
    let is_unknown_address = said
        .as_deref()
        .is_none_or(|text| text.starts_with("Cannot "));
    if is_unknown_address {
        return Failure::new(Kind::Missing, "This server has no such operation.")
            .next("`pinler api list` shows what it offers.");
    }
    Failure::new(Kind::Missing, sentence(said, ""))
}

fn too_often(answer: &Answer, said: Option<String>) -> Failure {
    let failure = Failure::new(
        Kind::Limit,
        sentence(said, "Too many requests in a short time."),
    );
    match answer.retry_after() {
        Some(seconds) => failure
            .next(format!("Try again in {seconds} seconds."))
            .with("retryAfterSeconds", seconds),
        None => failure.next("Try again later."),
    }
}

/// Words of a server that lacks a setting, not one that failed for a moment.
const NOT_SET_UP: [&str; 5] = [
    "not set up",
    "requires configuration",
    "is disabled",
    "requires an operator",
    "configure ",
];

fn broken(status: u16, said: Option<String>) -> Failure {
    let lacks_setting = said.as_deref().is_some_and(|text| {
        let text = text.to_lowercase();
        NOT_SET_UP.iter().any(|words| text.contains(words))
    });
    if status == 503 && lacks_setting {
        let otherwise = "This server does not offer it.";
        return Failure::new(Kind::Missing, sentence(said, otherwise))
            .next("An operator of this server sets it up; until then it stays off.");
    }
    let otherwise = format!("The server failed (HTTP {status}).");
    Failure::new(Kind::Server, sentence(said, &otherwise))
        .next("Try again in a moment. `pinler whoami` shows whether the server answers.")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer(status: u16, body: &Value) -> Answer {
        let headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        Answer::new(status, headers, body.to_string())
    }

    fn kind_of(status: u16) -> Kind {
        let body = json!({ "statusCode": status, "message": "Because." });
        refusal(&answer(status, &body), Sender::Key).kind
    }

    #[test]
    fn a_setting_the_server_lacks_is_not_a_failure_for_a_moment() {
        let lacks = json!({ "statusCode": 503, "message": "Keyword data is not set up on this installation." });
        let failure = refusal(&answer(503, &lacks), Sender::Key);
        assert_eq!(failure.kind, Kind::Missing);
        let busy = json!({ "statusCode": 503, "message": "Your workspace could not be opened. Try again in a moment." });
        assert_eq!(refusal(&answer(503, &busy), Sender::Key).kind, Kind::Server);
    }

    #[test]
    fn each_status_has_its_exit_code() {
        for (status, kind) in [
            (400, Kind::Usage),
            (401, Kind::SignedOut),
            (402, Kind::Limit),
            (403, Kind::Refused),
            (404, Kind::Missing),
            (409, Kind::Refused),
            (422, Kind::Run),
            (429, Kind::Limit),
            (500, Kind::Server),
            (502, Kind::Server),
            (503, Kind::Server),
            (302, Kind::Server),
        ] {
            assert_eq!(kind_of(status), kind, "{status}");
        }
    }

    #[test]
    fn the_sentence_of_the_server_is_the_message() {
        let old = json!({ "statusCode": 400, "message": ["name is empty", "domain is wrong"], "error": "Bad Request" });
        let failure = refusal(&answer(400, &old), Sender::Key);
        assert_eq!(failure.message, "name is empty domain is wrong");
        let new = json!({
            "status": 400,
            "code": "validation_failed",
            "message": "The request breaks a rule.",
            "errors": [{ "path": "name", "message": "must not be empty" }],
        });
        let failure = refusal(&answer(400, &new), Sender::Key);
        assert_eq!(failure.message, "The request breaks a rule.");
        assert_eq!(failure.next, ["name: must not be empty"]);
        assert_eq!(failure.more["code"], "validation_failed");
        assert_eq!(failure.more["status"], 400);
    }

    #[test]
    fn without_a_key_the_advice_is_to_sign_in() {
        let failure = refusal(&answer(401, &json!({})), Sender::Nobody);
        assert_eq!(failure.message, "You are not signed in.");
        let failure = refusal(&answer(401, &json!({})), Sender::Key);
        assert!(failure.message.contains("did not accept your key"));
    }

    #[test]
    fn an_address_the_server_does_not_know_is_told_from_a_missing_record() {
        let unknown = json!({ "statusCode": 404, "message": "Cannot GET /v1/toolbox/tools" });
        let failure = refusal(&answer(404, &unknown), Sender::Key);
        assert_eq!(failure.message, "This server has no such operation.");
        let record = json!({ "statusCode": 404, "message": "Project was not found." });
        let failure = refusal(&answer(404, &record), Sender::Key);
        assert_eq!(failure.message, "Project was not found.");
    }

    #[test]
    fn a_wait_is_passed_on() {
        let mut limited = answer(429, &json!({ "message": "Too many checks." }));
        limited
            .headers
            .push(("retry-after".to_owned(), "42".to_owned()));
        let failure = refusal(&limited, Sender::Key);
        assert_eq!(failure.next, ["Try again in 42 seconds."]);
        assert_eq!(failure.more["retryAfterSeconds"], 42);
    }

    #[test]
    fn a_broken_document_is_the_fault_of_the_server() {
        let headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        let broken = Answer::new(200, headers, "{\"status\":".to_owned());
        let failure = broken.json().expect_err("it is broken");
        assert_eq!(failure.kind, Kind::Server);
    }
}
