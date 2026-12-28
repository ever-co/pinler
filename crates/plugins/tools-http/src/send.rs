// SPDX-License-Identifier: Apache-2.0
//! One call of a tool on the wire: its bytes, the addresses an answer leads to, and what goes wrong on the way.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_catalog_api::Method as Asked;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_plugin_api::outbound::{
    Bytes, CallOptions, HttpRequest, Method, Outbound, OutboundError, Reason, Redirects,
};
use ever_pinler_tool_runner_api::{BROKEN_ANSWER, NOT_REACHED, REFUSED};
use ever_pinler_tool_template::runner::refused;
use ever_pinler_tool_template::{Body, Call, Credentials, Payload, PreparedTool, Received};
use serde_json::Value;
use url::Url;

/// The most an answer may hold.
pub(crate) const LARGEST_ANSWER: u64 = 16 * 1024 * 1024;
/// The most addresses one call is led on to.
const MOST_HOPS: u8 = 5;

/// What one call needs besides itself.
pub(crate) struct Wire<'a> {
    pub(crate) outbound: &'a Arc<dyn Outbound>,
    pub(crate) tool: &'a PreparedTool,
    pub(crate) scope: &'a Value,
    pub(crate) credentials: &'a Credentials,
    pub(crate) time_left: Duration,
}

/// The answer, and how many calls went out for it.
pub(crate) struct Sent {
    pub(crate) received: Received,
    pub(crate) calls: u32,
}

/// Sends a call, signed, and follows the addresses its answers lead to while they stay inside the origins of the service.
pub(crate) async fn send(wire: &Wire<'_>, mut call: Call) -> Result<Sent, CallError> {
    wire.tool
        .sign(&mut call, wire.credentials)
        .map_err(|error| refused(&error))?;
    let mut calls = 0;
    let mut request = request_of(&call, wire)?;
    loop {
        calls += 1;
        let answer = wire.outbound.send(request.clone()).await;
        let answer = answer.map_err(|error| failed(&error, wire.credentials, calls))?;
        let location = answer.header("location").map(str::to_owned);
        let is_redirect = (300..400).contains(&answer.status) && location.is_some();
        if !is_redirect {
            let body = Payload::Text(answer.text().into_owned());
            let received = Received {
                status: answer.status,
                headers: answer.headers,
                body,
            };
            return Ok(Sent { received, calls });
        }
        if calls > u32::from(MOST_HOPS) {
            let log = format!("the service led the call on more than {MOST_HOPS} times");
            return Err(CallError::permanent(BROKEN_ANSWER, log));
        }
        let location = location.unwrap_or_default();
        let next = wire.tool.follow(wire.scope, &request.url, &location);
        let next = next.map_err(|error| CallError::permanent(BROKEN_ANSWER, error.to_string()))?;
        led_on(&mut request, answer.status, next);
    }
}

/// The request again for the address an answer led to. Another host gets neither the headers nor the body, as both may
/// hold what only the first host may read; an answer other than 307 and 308 turns the call into a GET without a body.
fn led_on(request: &mut HttpRequest, status: u16, next: Url) {
    let same_host = next.host_str() == request.url.host_str();
    if !same_host {
        request.headers.clear();
        request.body = Bytes::default();
    }
    if !matches!(status, 307 | 308) {
        request.method = Method::Get;
        request.body = Bytes::default();
        request
            .headers
            .retain(|(name, _)| !name.eq_ignore_ascii_case("content-type"));
    }
    request.url = next;
}

fn request_of(call: &Call, wire: &Wire<'_>) -> Result<HttpRequest, CallError> {
    let method = match call.method {
        Asked::Get => Method::Get,
        Asked::Post => Method::Post,
        Asked::Put => Method::Put,
        Asked::Patch => Method::Patch,
        Asked::Delete => Method::Delete,
    };
    let mut request = HttpRequest::new(method, call.url.clone());
    request.headers.clone_from(&call.headers);
    let has_kind = request
        .headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-type"));
    let (kind, body) = match &call.body {
        Body::None => (None, Vec::new()),
        Body::Json(value) => (
            (!has_kind).then(|| "application/json".to_owned()),
            value.to_string().into_bytes(),
        ),
        Body::Form(pairs) => (
            (!has_kind).then(|| "application/x-www-form-urlencoded".to_owned()),
            form(pairs).into_bytes(),
        ),
        Body::Parts(pairs) => {
            let boundary = boundary();
            let kind = format!("multipart/form-data; boundary={boundary}");
            (Some(kind), parts(pairs, &boundary)?.into_bytes())
        }
        Body::Text(text) => (
            (!has_kind).then(|| "text/plain; charset=utf-8".to_owned()),
            text.clone().into_bytes(),
        ),
    };
    if let Some(kind) = kind {
        request.headers.push(("Content-Type".to_owned(), kind));
    }
    request.body = Bytes(body);
    let longest = wire.tool.longest_call().min(wire.time_left);
    Ok(request.options(CallOptions {
        timeout_ms: u64::try_from(longest.as_millis())
            .unwrap_or(u64::MAX)
            .max(1),
        max_bytes: LARGEST_ANSWER,
        redirects: Redirects::Return,
        web_ports_only: true,
        ..CallOptions::default()
    }))
}

/// A boundary for the parts of one body, new for every call, so that no value can be written to end a part early.
fn boundary() -> String {
    format!("pinler-part-{}", SystemIds.next().simple())
}

fn form(pairs: &[(String, String)]) -> String {
    let mut written = url::form_urlencoded::Serializer::new(String::new());
    for (name, value) in pairs {
        written.append_pair(name, value);
    }
    written.finish()
}

fn parts(pairs: &[(String, String)], boundary: &str) -> Result<String, CallError> {
    let mut written = String::new();
    for (name, value) in pairs {
        if name.contains(boundary) || value.contains(boundary) {
            let log = "a value of the form holds the boundary between its parts";
            return Err(CallError::permanent(REFUSED, log));
        }
        let name = name.replace(['"', '\r', '\n'], "");
        let part = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        );
        written.push_str(&part);
    }
    Ok(written + &format!("--{boundary}--\r\n"))
}

/// A call that got no answer. Nothing says whether a call that timed out or broke off was done, so it is never sent
/// again. A service that led the call on took it, so what goes wrong after that leaves the outcome unknown too.
fn failed(error: &OutboundError, credentials: &Credentials, calls: u32) -> CallError {
    let log = credentials.hidden_in(&error.log);
    if calls > 1 {
        return CallError::outcome_unknown(log);
    }
    match error.reason {
        Reason::TimedOut | Reason::ConnectionClosed | Reason::Other => {
            CallError::outcome_unknown(log)
        }
        Reason::TooLarge => {
            let log = format!(
                "the answer is larger than {} MB: {log}",
                LARGEST_ANSWER / 1024 / 1024
            );
            CallError::permanent(BROKEN_ANSWER, log)
        }
        Reason::RedirectRefused | Reason::TooManyRedirects => {
            CallError::permanent(BROKEN_ANSWER, log)
        }
        reason if reason.reached_nobody() => CallError::permanent(NOT_REACHED, log),
        _ => CallError::permanent(REFUSED, format!("the call was not made: {log}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn posted() -> HttpRequest {
        let url = Url::parse("https://api.example.com/lists").unwrap_or_else(|_| unreachable!());
        let mut request = HttpRequest::new(Method::Post, url);
        request
            .headers
            .push(("X-Key".to_owned(), "made-up".to_owned()));
        request.body = Bytes(b"name=Roe".to_vec());
        request
    }

    fn to(address: &str) -> Url {
        Url::parse(address).unwrap_or_else(|_| unreachable!())
    }

    #[test]
    fn another_host_gets_neither_the_headers_nor_the_body() {
        let mut request = posted();
        led_on(&mut request, 307, to("https://files.example.com/lists"));
        let sent = (request.method, request.headers.len(), request.body.0.len());
        assert_eq!(sent, (Method::Post, 0, 0));
        let mut request = posted();
        led_on(&mut request, 308, to("https://api.example.com/v2/lists"));
        let kept = (request.method, request.headers.len(), request.body.0.len());
        assert_eq!(
            kept,
            (Method::Post, 1, 8),
            "the same host gets the call as it was"
        );
        let mut request = posted();
        led_on(&mut request, 303, to("https://api.example.com/lists/1"));
        assert_eq!((request.method, request.body.0.len()), (Method::Get, 0));
    }

    #[test]
    fn each_body_of_parts_has_its_own_boundary_that_no_value_holds() {
        let (one, other) = (boundary(), boundary());
        assert_ne!(one, other);
        let pairs = vec![("name".to_owned(), "Roe".to_owned())];
        let written = parts(&pairs, &one).unwrap_or_default();
        assert!(written.starts_with(&format!("--{one}\r\n")), "{written}");
        let sly = vec![("name".to_owned(), format!("Roe\r\n--{one}--"))];
        let refused = parts(&sly, &one).map_err(|error| error.code);
        assert_eq!(refused, Err(REFUSED.into()));
    }
}
