// SPDX-License-Identifier: Apache-2.0
//! An answer engine over the presets whose accounts a workspace filled in.

use ever_pinler_answer_engine_api::{
    AnswerEngine, Asked, Collected, NO_SLOW_MODE, Question, QuestionPlan, Route, Routes, Ticket,
    UNKNOWN_ENGINE, checked_answer, question_problem,
};
use ever_pinler_answer_engine_api::{EngineAnswer, Market, SearchesOffer};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{
    Bytes, CallOptions, HttpAnswer, HttpRequest, Method, OutboundError, Reason,
};
use serde_json::Value;
use url::Url;

use crate::preset::{Preset, PresetRoute, Wire};
use crate::{chat, gemini, messages, responses};

/// The longest wait for an answer: a search and a long answer take a while.
const ANSWER_MS: u64 = 120_000;
/// The largest reply read.
const LARGEST_REPLY: u64 = 4 * 1024 * 1024;
/// Where the suppliers put their short name of a failure.
const FAILURE_CODES: [&str; 5] = [
    "/error/code",
    "/error/status",
    "/error/type",
    "/code",
    "/type",
];
/// The longest such name kept for the log.
const LONGEST_CODE: usize = 40;

/// One route as this workspace can ask it.
#[derive(Debug, Clone)]
struct Served {
    route: Route,
    asked: PresetRoute,
    interface: Wire,
    address: Url,
    /// The credential field of the key, when the account has one.
    key_field: Option<String>,
    /// A server the workspace runs itself, often inside its own network.
    own_server: bool,
}

/// The routes of every preset whose account the workspace filled in.
pub struct WireEngine {
    host: HostHandle,
    served: Vec<Served>,
}

impl WireEngine {
    /// The engine of one connection.
    #[must_use]
    pub fn new(host: HostHandle, presets: &[Preset]) -> Self {
        let served = presets
            .iter()
            .flat_map(|preset| served(&host, preset))
            .collect();
        Self { host, served }
    }

    /// The key of the account a route is asked with, when it has one.
    fn key(&self, served: &Served) -> Answer<Option<&str>> {
        let Some(field) = &served.key_field else {
            return Ok(None);
        };
        Ok(Some(self.host.secret(field)?.reveal().trim()))
    }

    fn find(&self, key: &str) -> Answer<&Served> {
        let found = self.served.iter().find(|served| served.route.id == key);
        found.ok_or_else(|| {
            let log = format!("no route {key}");
            CallError::permanent("unknown_engine", log).person(UNKNOWN_ENGINE)
        })
    }

    /// The route of a question that may be asked, and whether it is asked from the route's default place.
    fn checked(&self, question: &Question) -> Answer<(&Served, bool)> {
        let served = self.find(&question.engine)?;
        if let Some(sentence) = question_problem(question) {
            return Err(CallError::permanent("invalid_question", sentence).person(sentence));
        }
        if served.route.price_in(question.mode).is_none() {
            let log = format!("{} has no slow mode", served.route.id);
            return Err(CallError::permanent("no_slow_mode", log).person(NO_SLOW_MODE));
        }
        let default_place = !served.route.places.reaches(&question.market.country);
        Ok((served, default_place))
    }

    fn request(&self, served: &Served, question: &Question) -> Answer<HttpRequest> {
        let base = served.address.as_str().trim_end_matches('/');
        let address = format!("{base}/{}", path(served.interface, &served.asked));
        let url = Url::parse(&address)
            .map_err(|error| CallError::halt("invalid_address", error.to_string()))?;
        let mut request = HttpRequest::new(Method::Post, url);
        let mut headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        if let Some(key) = self.key(served)? {
            headers.extend(key_headers(served.interface, key));
        }
        request.headers = headers;
        let asked = body(
            served.interface,
            &served.asked,
            &question.prompt,
            &question.market,
        );
        let bytes = serde_json::to_vec(&asked)
            .map_err(|error| CallError::permanent("invalid_body", error.to_string()))?;
        request.body = Bytes(bytes);
        request.options = CallOptions {
            timeout_ms: ANSWER_MS,
            max_bytes: LARGEST_REPLY,
            private_network: served.own_server,
            ..CallOptions::default()
        };
        Ok(request)
    }
}

/// Where a route of an interface answers, after the address of its supplier.
fn path(interface: Wire, route: &PresetRoute) -> String {
    match interface {
        Wire::Chat => chat::PATH.to_owned(),
        Wire::Responses => responses::PATH.to_owned(),
        Wire::Messages => messages::PATH.to_owned(),
        Wire::Gemini => gemini::path(route),
    }
}

/// The headers that carry the key, as each interface expects it.
fn key_headers(interface: Wire, key: &str) -> Vec<(String, String)> {
    match interface {
        Wire::Chat | Wire::Responses => vec![("authorization".to_owned(), format!("Bearer {key}"))],
        Wire::Messages => vec![
            ("x-api-key".to_owned(), key.to_owned()),
            ("anthropic-version".to_owned(), messages::VERSION.to_owned()),
        ],
        Wire::Gemini => vec![("x-goog-api-key".to_owned(), key.to_owned())],
    }
}

fn body(interface: Wire, route: &PresetRoute, prompt: &str, market: &Market) -> Value {
    match interface {
        Wire::Chat => chat::body(route, prompt, market),
        Wire::Responses => responses::body(route, prompt, market),
        Wire::Messages => messages::body(route, prompt, market),
        Wire::Gemini => gemini::body(route, prompt, market),
    }
}

fn read_reply(
    interface: Wire,
    body: &[u8],
    searches: SearchesOffer,
) -> Result<EngineAnswer, String> {
    match interface {
        Wire::Chat => chat::read_reply(body, searches),
        Wire::Responses => responses::read_reply(body, searches),
        Wire::Messages => messages::read_reply(body, searches),
        Wire::Gemini => gemini::read_reply(body, searches),
    }
}

/// A credential with a value.
fn filled<'a>(host: &'a HostHandle, field: &str) -> Option<&'a str> {
    let value = host.secret(field).ok()?.reveal().trim();
    (!value.is_empty()).then_some(value)
}

fn address_of(host: &HostHandle, preset: &Preset) -> Option<Url> {
    if let Some(address) = &preset.address {
        return Some(address.clone());
    }
    let field = preset.address_field.as_deref()?;
    let address = Url::parse(filled(host, field)?).ok()?;
    matches!(address.scheme(), "http" | "https").then_some(address)
}

fn served(host: &HostHandle, preset: &Preset) -> Vec<Served> {
    let key_field = preset.key_field.as_deref();
    let has_key = key_field.is_some_and(|field| filled(host, field).is_some());
    if !has_key && !preset.key_optional {
        return Vec::new();
    }
    let Some(address) = address_of(host, preset) else {
        return Vec::new();
    };
    let routes = match preset.models_field.as_deref() {
        Some(field) => preset.named_routes(filled(host, field).unwrap_or_default()),
        None => preset.routes.clone(),
    };
    let key_field = key_field.filter(|_| has_key).map(str::to_owned);
    let own_server = preset.address_field.is_some();
    let served = routes.into_iter().map(|asked| Served {
        route: asked.route(&preset.id),
        asked,
        interface: preset.wire,
        address: address.clone(),
        key_field: key_field.clone(),
        own_server,
    });
    served.collect()
}

/// A call that got no answer. Asking again later may work where nothing was sent. An address that can never be reached
/// waits for a person, and an answer that was lost may have been made and charged for.
fn unreached(error: OutboundError) -> CallError {
    match error.reason {
        Reason::AddressNotPublic
        | Reason::PortNotAllowed
        | Reason::SchemeNotAllowed
        | Reason::HostNotGranted
        | Reason::NameNotFound
        | Reason::CertificateExpired
        | Reason::CertificateForAnotherName
        | Reason::CertificateNotVerified
        | Reason::CertificateSelfSigned => CallError::halt("address_not_reached", error.log),
        _ => error.into(),
    }
}

/// A reply that is no answer: an account that cannot work until a person acts, a supplier that turned the question
/// away, or a refused question. After any other failure of the supplier the answer may have been made and charged for,
/// so the question is asked again only after one of `free_failures`, and not before the time the supplier names.
fn refused(reply: &HttpAnswer, free_failures: &[u16], key: &str) -> CallError {
    let code = failure_code(&reply.body.0).filter(|code| !shows_key(code, key));
    let log = match code {
        Some(code) => format!("status {}: {code}", reply.status),
        None => format!("status {}", reply.status),
    };
    let later = |code: &'static str, log: String| {
        let error = CallError::retry(code, log);
        match seconds_to_wait(reply) {
            Some(seconds) => error.wait(seconds),
            None => error,
        }
    };
    match reply.status {
        401..=403 => CallError::halt("account_refused", log),
        425 | 429 | 503 | 529 => later("supplier_busy", log),
        status if free_failures.contains(&status) => later("supplier_failed", log),
        408 | 500..=599 => CallError::outcome_unknown(log),
        _ => CallError::permanent("question_refused", log),
    }
}

/// The supplier's short name of a failure. Its sentence can repeat the key or the question, so it is never kept.
fn failure_code(body: &[u8]) -> Option<String> {
    let reply: Value = serde_json::from_slice(body).ok()?;
    let named = FAILURE_CODES.iter().filter_map(|at| reply.pointer(at));
    let mut named = named.filter_map(Value::as_str);
    named.find(|code| is_code(code)).map(str::to_owned)
}

/// Whether a name holds the key or a part of it.
fn shows_key(code: &str, key: &str) -> bool {
    !key.is_empty() && (code.contains(key) || key.contains(code))
}

fn seconds_to_wait(reply: &HttpAnswer) -> Option<u64> {
    reply.header("retry-after")?.trim().parse().ok()
}

fn is_code(text: &str) -> bool {
    let is_part = |sign: u8| sign.is_ascii_alphanumeric() || b"_-.".contains(&sign);
    (1..=LONGEST_CODE).contains(&text.len()) && text.bytes().all(is_part)
}

#[async_trait]
impl AnswerEngine for WireEngine {
    async fn routes(&self, _: &Call, _: Nothing) -> Answer<Routes> {
        let routes = self.served.iter().map(|served| served.route.clone());
        Ok(Routes {
            routes: routes.collect(),
        })
    }

    async fn plan(&self, _: &Call, question: Question) -> Answer<QuestionPlan> {
        let (served, default_place) = self.checked(&question)?;
        Ok(QuestionPlan {
            price_micros: served.route.price_in(question.mode).unwrap_or_default(),
            seconds: served.asked.seconds(),
            default_place,
        })
    }

    async fn ask(&self, _: &Call, question: Question) -> Answer<Asked> {
        let (served, default_place) = self.checked(&question)?;
        let request = self.request(served, &question)?;
        let http = self.host.http()?;
        let reply = http.send(request).await.map_err(unreached)?;
        if !(200..300).contains(&reply.status) {
            let key = self.key(served)?.unwrap_or_default();
            return Err(refused(&reply, &served.asked.free_failures, key));
        }
        let read = read_reply(served.interface, &reply.body.0, served.route.searches);
        let mut answer = read.map_err(|log| CallError::permanent("unreadable_answer", log))?;
        answer.default_place = default_place;
        let answer = checked_answer(&served.route, answer)?;
        Ok(Asked::Answered { answer })
    }

    async fn collect(&self, _: &Call, ticket: Ticket) -> Answer<Collected> {
        let log = format!("{} has no slow mode, so no ticket", ticket.engine);
        Err(CallError::permanent("unknown_ticket", log))
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use serde_json::json;

    use super::*;

    fn end(error: &CallError) -> (&str, Failure) {
        (error.code.as_ref(), error.kind)
    }

    fn reply(status: u16) -> HttpAnswer {
        HttpAnswer {
            status,
            url: Url::parse("https://api.example.com/v1").expect("an address"),
            headers: Vec::new(),
            body: Bytes::default(),
        }
    }

    #[test]
    fn a_question_the_supplier_turned_away_is_worth_another_try() {
        for status in [425, 429, 503, 529] {
            let error = refused(&reply(status), &[], "");
            assert_eq!(end(&error), ("supplier_busy", Failure::Retry), "{status}");
        }
    }

    #[test]
    fn a_question_that_may_have_been_answered_is_worth_no_other_try() {
        for status in [408, 500, 502, 504, 520] {
            let error = refused(&reply(status), &[], "");
            let unknown = ("outcome_unknown", Failure::Permanent);
            assert_eq!(end(&error), unknown, "{status}");
        }
    }

    #[test]
    fn a_failure_the_supplier_does_not_charge_for_is_worth_another_try() {
        let error = refused(&reply(502), &[500, 502], "");
        assert_eq!(end(&error), ("supplier_failed", Failure::Retry));
        let error = refused(&reply(504), &[500, 502], "");
        assert_eq!(end(&error), ("outcome_unknown", Failure::Permanent));
    }

    #[test]
    fn a_refused_account_waits_for_a_person_and_a_refused_question_ends() {
        for status in [401, 402, 403] {
            let error = refused(&reply(status), &[], "");
            assert_eq!(end(&error), ("account_refused", Failure::Halt), "{status}");
        }
        for status in [400, 404, 409, 422] {
            let error = refused(&reply(status), &[], "");
            let refused = ("question_refused", Failure::Permanent);
            assert_eq!(end(&error), refused, "{status}");
        }
    }

    #[test]
    fn a_refusal_is_logged_with_its_short_code_and_never_with_its_sentence() {
        let sentence = "Incorrect API key provided: made-up-*****-key.";
        let long = "a".repeat(41);
        let replies = [
            (
                json!({ "error": { "message": sentence, "code": "invalid_api_key" } }),
                "status 401: invalid_api_key",
            ),
            (
                json!({ "error": { "message": sentence, "code": 401, "status": "UNAUTHENTICATED" } }),
                "status 401: UNAUTHENTICATED",
            ),
            (
                json!({ "type": "error", "error": { "type": "authentication_error", "message": sentence } }),
                "status 401: authentication_error",
            ),
            (
                json!({ "message": sentence, "code": "1300" }),
                "status 401: 1300",
            ),
            (json!({ "code": sentence, "error": sentence }), "status 401"),
            (json!({ "code": long, "type": "" }), "status 401"),
            (json!(sentence), "status 401"),
        ];
        for (body, log) in replies {
            let mut refusal = reply(401);
            refusal.body = Bytes(body.to_string().into_bytes());
            assert_eq!(refused(&refusal, &[], "").log, log);
        }
        let mut refusal = reply(401);
        refusal.body = Bytes(sentence.as_bytes().to_vec());
        assert_eq!(refused(&refusal, &[], "").log, "status 401");
    }

    #[test]
    fn a_short_code_that_holds_the_key_or_a_part_of_it_is_not_logged() {
        let key = "made-up-key-0001";
        for (code, log) in [
            ("bad.made-up-key-0001", "status 401"),
            ("key-0001", "status 401"),
            ("invalid_api_key", "status 401: invalid_api_key"),
        ] {
            let mut refusal = reply(401);
            refusal.body = Bytes(json!({ "code": code }).to_string().into_bytes());
            assert_eq!(refused(&refusal, &[], key).log, log);
        }
    }

    #[test]
    fn a_busy_supplier_says_when_it_can_be_asked_again() {
        let after = |status, wait: &str| {
            let mut busy = reply(status);
            busy.headers = vec![("Retry-After".to_owned(), wait.to_owned())];
            refused(&busy, &[500], "").wait_seconds
        };
        assert_eq!(after(429, " 30 "), Some(30));
        assert_eq!(after(500, "7"), Some(7));
        assert_eq!(after(429, "Thu, 24 Dec 2026 09:00:00 GMT"), None);
        assert_eq!(after(504, "30"), None);
    }

    #[test]
    fn a_call_without_an_answer_is_worth_another_try_only_when_nothing_was_sent() {
        let ends = [
            (Reason::ConnectionRefused, "not_reached", Failure::Retry),
            (Reason::ConnectionTimedOut, "not_reached", Failure::Retry),
            (Reason::NameNotFound, "address_not_reached", Failure::Halt),
            (Reason::TooLarge, "outcome_unknown", Failure::Permanent),
            (Reason::Other, "outcome_unknown", Failure::Permanent),
        ];
        for (reason, code, kind) in ends {
            let error = unreached(OutboundError::new(reason, "a made-up failure"));
            assert_eq!(end(&error), (code, kind), "{reason:?}");
        }
        for reason in [Reason::ConnectionClosed, Reason::TimedOut] {
            let error = unreached(OutboundError::new(reason, "a made-up failure"));
            assert_eq!(error.code, CallError::ANSWER_LOST, "{reason:?}");
        }
    }
}
