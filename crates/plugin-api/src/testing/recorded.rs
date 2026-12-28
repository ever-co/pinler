// SPDX-License-Identifier: Apache-2.0
//! A client for other servers that answers from recorded exchanges, in the format of the stand-in server
//! (`tests/standin`), so a plugin and a library are tested over the same files as the browser tests.
//!
//! An exchange file holds `exchanges`, each with a `name`, the `request` it fits and its `answer`, and may hold `dns` with
//! the text records of names. A name whose lookup fails is written `{ "reason": "name_not_resolved" }` or
//! `{ "reason": "name_not_found" }` in place of its records; a name the file does not hold has none. The first exchange that fits answers; `times` and `after` make one step aside, as in the
//! stand-in. One member exists here only: an answer `{ "reason": "timed_out" }` is a call without an answer, for every
//! [`Reason`] a test needs. The limits of a call hold as the guarded client keeps them: the byte limit, the hosts that
//! were granted, the ports of the web, the schemes and an address with a name and a password in it. A redirect is
//! followed by the rule of the guarded client, [`redirect`]: a key stays behind on another origin, and a 307 or a 308
//! sends the same method and body again.
//!
//! A request that no exchange fits stops the test with a sentence that names the request and the exchanges, so a wrong
//! address in a file never passes as a server that is down. A test that wants the failure asks for
//! [`Recorded::refuse_unfitted`].
//!
//! The files are given as text, so a test reads them with `include_str!`; a file an answer names comes with
//! [`Recorded::with_file`].

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use serde_json::{Map, Number, Value};

use crate::outbound::{
    BodyReader, HttpRequest, HttpStream, Method, Outbound, OutboundError, Reason, redirect,
};

const FILE_MEMBERS: &[&str] = &["about", "exchanges", "dns"];
const EXCHANGE_MEMBERS: &[&str] = &["name", "request", "answer", "times", "after"];
/// Parts of the stand-in format this client does not serve, with what to write here instead.
const STAND_IN_ONLY: &[(&str, &str)] = &[
    (
        "codeHost",
        "it answers calls no exchange describes in the stand-in only: write each call as an exchange",
    ),
    (
        "identity",
        "it answers calls no exchange describes in the stand-in only: write each call as an exchange",
    ),
    (
        "delayMs",
        "an answer is never late here: write a call that gets no answer in time as \"answer\": { \"reason\": \"timed_out\" }",
    ),
    (
        "gate",
        "an answer is never held back here: write the order of answers with \"after\"",
    ),
];
const REQUEST_MEMBERS: &[&str] = &["method", "url", "query", "headers", "body", "bodyIncludes"];
const ANSWER_MEMBERS: &[&str] = &["status", "headers", "json", "text", "file", "reason"];

/// One recorded exchange.
#[derive(Debug, Clone)]
struct Exchange {
    name: String,
    request: Map<String, Value>,
    answer: Map<String, Value>,
    times: Option<u64>,
    after: Option<String>,
    served: u64,
}

#[derive(Debug, Default)]
struct Book {
    exchanges: Vec<Exchange>,
    records: BTreeMap<String, Result<Vec<String>, Reason>>,
    asked: Vec<HttpRequest>,
    unanswered: Vec<String>,
}

/// Answers calls from recorded exchanges and remembers what was asked.
#[derive(Debug, Default)]
pub struct Recorded {
    book: Mutex<Book>,
    files: BTreeMap<String, Vec<u8>>,
    piece_size: Option<usize>,
    unfitted_refused: bool,
}

fn refuse_unknown(value: &Map<String, Value>, allowed: &[&str], place: &str) {
    for (member, instead) in STAND_IN_ONLY {
        assert!(
            !value.contains_key(*member),
            "{place} has \"{member}\", a part of the stand-in this client does not serve: {instead}"
        );
    }
    for member in value.keys() {
        assert!(
            allowed.contains(&member.as_str()),
            "{place} has the unknown member \"{member}\""
        );
    }
}

fn object(value: Option<&Value>, place: &str) -> Map<String, Value> {
    let found = value.and_then(Value::as_object);
    assert!(found.is_some(), "{place} must be an object");
    found.cloned().unwrap_or_default()
}

fn exchange(value: &Value) -> Exchange {
    let value = object(Some(value), "an exchange");
    let name = value.get("name").and_then(Value::as_str);
    let name = name.expect("an exchange needs a name").to_owned();
    let place = format!("the exchange \"{name}\"");
    refuse_unknown(&value, EXCHANGE_MEMBERS, &place);
    let request = object(value.get("request"), &format!("{place}, request,"));
    assert!(
        request.get("url").is_some_and(Value::is_string),
        "{place} needs request.url"
    );
    refuse_unknown(&request, REQUEST_MEMBERS, &format!("{place}, request,"));
    let answer = object(value.get("answer"), &format!("{place}, answer,"));
    refuse_unknown(&answer, ANSWER_MEMBERS, &format!("{place}, answer,"));
    let bodies = ["json", "text", "file", "reason"]
        .iter()
        .filter(|kind| answer.contains_key(**kind));
    assert!(
        bodies.count() <= 1,
        "{place} answers with more than one of json, text, file and reason"
    );
    Exchange {
        name,
        request,
        answer,
        times: value.get("times").and_then(Value::as_u64),
        after: value
            .get("after")
            .and_then(Value::as_str)
            .map(str::to_owned),
        served: 0,
    }
}

/// The text records of a name, or why its lookup fails.
fn lookup(name: &str, entry: &Value) -> Result<Vec<String>, Reason> {
    let place = format!("the name \"{name}\" under dns");
    if let Some(records) = entry.as_array() {
        let texts = records.iter().map(|one| one.as_str().map(str::to_owned));
        let texts: Option<Vec<String>> = texts.collect();
        assert!(texts.is_some(), "{place} lists something that is no text");
        return Ok(texts.unwrap_or_default());
    }
    let failure = entry.as_object().filter(|failure| failure.len() == 1);
    let said = failure.and_then(|failure| failure.get("reason"));
    let said = said.and_then(Value::as_str);
    let known = [
        ("name_not_resolved", Reason::NameNotResolved),
        ("name_not_found", Reason::NameNotFound),
    ];
    let found = known.iter().find(|(name, _)| Some(*name) == said);
    assert!(
        found.is_some(),
        "{place} must be a list of texts, {{ \"reason\": \"name_not_resolved\" }} or {{ \"reason\": \"name_not_found\" }}"
    );
    Err(found.map_or(Reason::Other, |(_, reason)| *reason))
}

impl Recorded {
    /// The exchanges of these files, in order.
    #[must_use]
    pub fn from_files(texts: &[&str]) -> Self {
        let mut book = Book::default();
        for text in texts {
            let document: Value = serde_json::from_str(text).expect("an exchange file in JSON");
            let document = object(Some(&document), "an exchange file");
            refuse_unknown(&document, FILE_MEMBERS, "the exchange file");
            let exchanges = document.get("exchanges").and_then(Value::as_array);
            book.exchanges
                .extend(exchanges.into_iter().flatten().map(exchange));
            let names = document.get("dns").and_then(Value::as_object);
            for (name, entry) in names.into_iter().flatten() {
                book.records
                    .insert(name.to_ascii_lowercase(), lookup(name, entry));
            }
        }
        let names: Vec<&str> = book.exchanges.iter().map(|one| one.name.as_str()).collect();
        for waiting in &book.exchanges {
            let after = waiting.after.as_deref();
            let lost = after.filter(|name| !names.contains(name));
            assert!(
                lost.is_none(),
                "the exchange \"{}\" waits for one that is not there",
                waiting.name
            );
        }
        Self {
            book: Mutex::new(book),
            ..Self::default()
        }
    }

    /// The bytes of a file an answer names.
    #[must_use]
    pub fn with_file(mut self, name: &str, bytes: impl Into<Vec<u8>>) -> Self {
        self.files.insert(name.to_owned(), bytes.into());
        self
    }

    /// Bodies arrive in pieces of this many bytes, as they do from a slow server.
    #[must_use]
    pub const fn in_pieces(mut self, size: usize) -> Self {
        self.piece_size = Some(size);
        self
    }

    /// A request that no exchange fits fails as a refused connection, for a test that wants that failure.
    #[must_use]
    pub const fn refuse_unfitted(mut self) -> Self {
        self.unfitted_refused = true;
        self
    }

    /// Every request, in the order it came, the ones that led on included.
    #[must_use]
    pub fn asked(&self) -> Vec<HttpRequest> {
        self.book.lock().expect("the book").asked.clone()
    }

    /// The requests no exchange fitted, as method and address.
    #[must_use]
    pub fn unanswered(&self) -> Vec<String> {
        self.book.lock().expect("the book").unanswered.clone()
    }

    /// How often the exchange of this name answered.
    #[must_use]
    pub fn served(&self, name: &str) -> u64 {
        let book = self.book.lock().expect("the book");
        let found = book.exchanges.iter().filter(|one| one.name == name);
        found.map(|one| one.served).sum()
    }

    fn take(&self, request: &HttpRequest) -> Option<Exchange> {
        let mut book = self.book.lock().expect("the book");
        book.asked.push(request.clone());
        let answered: Vec<String> = book
            .exchanges
            .iter()
            .filter(|one| one.served > 0)
            .map(|one| one.name.clone())
            .collect();
        let is_left = |one: &Exchange| one.times.is_none_or(|times| one.served < times);
        let is_due = |one: &Exchange| {
            one.after
                .as_ref()
                .is_none_or(|name| answered.contains(name))
        };
        let found = book
            .exchanges
            .iter_mut()
            .find(|one| is_left(one) && is_due(one) && matches(&one.request, request));
        if let Some(found) = found {
            found.served += 1;
            return Some(found.clone());
        }
        let missing = format!("{} {}", method_name(request.method), request.url);
        book.unanswered.push(missing);
        None
    }

    fn body(&self, exchange: &Exchange) -> (Vec<u8>, &'static str) {
        let answer = &exchange.answer;
        if let Some(json) = answer.get("json") {
            return (json.to_string().into_bytes(), "application/json");
        }
        if let Some(file) = answer.get("file").and_then(Value::as_str) {
            let bytes = self.files.get(file);
            assert!(bytes.is_some(), "the file {file} was not given");
            return (
                bytes.cloned().unwrap_or_default(),
                "application/octet-stream",
            );
        }
        let text = answer
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        (text.as_bytes().to_vec(), "text/html; charset=utf-8")
    }

    fn answer(&self, request: &HttpRequest) -> Result<HttpStream, OutboundError> {
        check_allowed(request)?;
        let Some(exchange) = self.take(request) else {
            return Err(self.unfitted(request));
        };
        if let Some(reason) = exchange.answer.get("reason") {
            let reason: Reason = serde_json::from_value(reason.clone()).expect("a reason");
            let log = format!("recorded: {}", exchange.name);
            return Err(OutboundError::new(reason, log));
        }
        let status = exchange.answer.get("status").and_then(Value::as_u64);
        let status = u16::try_from(status.unwrap_or(200)).expect("a status");
        let (body, kind) = self.body(&exchange);
        let mut headers = vec![("content-type".to_owned(), kind.to_owned())];
        let named = exchange.answer.get("headers").and_then(Value::as_object);
        for (name, value) in named.into_iter().flatten() {
            let name = name.to_ascii_lowercase();
            headers.retain(|(header, _)| *header != name);
            headers.push((name, value.as_str().unwrap_or_default().to_owned()));
        }
        let reader = Pieces {
            body,
            size: self.piece_size,
            limit: request.options.max_bytes,
            read: 0,
        };
        Ok(HttpStream {
            status,
            url: request.url.clone(),
            headers,
            body: Box::new(reader),
        })
    }
}

impl Recorded {
    fn unfitted(&self, request: &HttpRequest) -> OutboundError {
        let asked = format!("{} {}", method_name(request.method), request.url);
        let known = self.known();
        assert!(
            self.unfitted_refused,
            "no recorded exchange fits {asked}. The exchanges are {known}"
        );
        let log = format!("no recorded exchange fits {request:?}");
        OutboundError::new(Reason::ConnectionRefused, log)
    }

    fn known(&self) -> String {
        let book = self.book.lock().expect("the book");
        let names = book.exchanges.iter().map(|one| format!("\"{}\"", one.name));
        names.collect::<Vec<_>>().join(", ")
    }
}

fn method_name(method: Method) -> String {
    let named = serde_json::to_value(method).expect("a method");
    named.as_str().unwrap_or_default().to_owned()
}

fn check_allowed(request: &HttpRequest) -> Result<(), OutboundError> {
    let url = &request.url;
    let host = url.host_str().unwrap_or_default().to_owned();
    if !matches!(url.scheme(), "http" | "https") {
        return Err(OutboundError::new(Reason::SchemeNotAllowed, host));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(OutboundError::new(Reason::RequestNotValid, host));
    }
    let port = url.port_or_known_default();
    let is_web_port = matches!(port, Some(80 | 443));
    if request.options.web_ports_only && !is_web_port {
        return Err(OutboundError::new(Reason::PortNotAllowed, host));
    }
    let granted = request.options.allowed_hosts.as_ref();
    let is_granted = granted.is_none_or(|hosts| hosts.iter().any(|one| one.covers(&host)));
    if !is_granted {
        return Err(OutboundError::new(Reason::HostNotGranted, host));
    }
    Ok(())
}

/// Every member of the pattern is in the value; lists have the same length.
fn contains(value: &Value, pattern: &Value) -> bool {
    match (value, pattern) {
        (Value::Array(values), Value::Array(patterns)) => {
            values.len() == patterns.len()
                && values
                    .iter()
                    .zip(patterns)
                    .all(|(value, pattern)| contains(value, pattern))
        }
        (Value::Object(values), Value::Object(patterns)) => {
            patterns.iter().all(|(key, pattern)| {
                values
                    .get(key)
                    .is_some_and(|value| contains(value, pattern))
            })
        }
        (_, Value::Array(_) | Value::Object(_)) => false,
        (Value::Number(value), Value::Number(pattern)) => same_number(value, pattern),
        (value, pattern) => value == pattern,
    }
}

/// Numbers are compared by value, as the stand-in compares them: `0` in a file fits the `0.0` a float of zero writes.
fn same_number(value: &Number, pattern: &Number) -> bool {
    value.as_f64() == pattern.as_f64()
}

/// `*` stands for any run of characters.
fn address_matches(pattern: &str, address: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = address.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        let Some(found) = rest.find(part) else {
            return false;
        };
        rest = &rest[found + part.len()..];
    }
    rest.ends_with(last)
}

fn matches(wanted: &Map<String, Value>, request: &HttpRequest) -> bool {
    let method = wanted
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET");
    if method != method_name(request.method) {
        return false;
    }
    let url = &request.url;
    let pattern = wanted
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let origin = url.origin().ascii_serialization();
    let address = if pattern.starts_with('/') {
        url.path().to_owned()
    } else {
        format!("{origin}{}", url.path())
    };
    if !address_matches(pattern, &address) {
        return false;
    }
    let query: Map<String, Value> = url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), Value::from(value.into_owned())))
        .collect();
    let fits_query = wanted
        .get("query")
        .is_none_or(|wanted| contains(&Value::Object(query), wanted));
    let headers: Map<String, Value> = request
        .headers
        .iter()
        .map(|(name, value)| (name.to_ascii_lowercase(), Value::from(value.clone())))
        .collect();
    let fits_headers = wanted
        .get("headers")
        .is_none_or(|wanted| contains(&Value::Object(headers), wanted));
    let body = String::from_utf8_lossy(&request.body.0);
    let fits_body = wanted.get("body").is_none_or(|wanted| {
        let parsed = serde_json::from_str::<Value>(&body);
        parsed.is_ok_and(|parsed| contains(&parsed, wanted))
    });
    let included = wanted.get("bodyIncludes").and_then(Value::as_array);
    let fits_text = included
        .into_iter()
        .flatten()
        .all(|text| text.as_str().is_some_and(|text| body.contains(text)));
    fits_query && fits_headers && fits_body && fits_text
}

/// A body in pieces that stops at the byte limit of the call.
struct Pieces {
    body: Vec<u8>,
    size: Option<usize>,
    limit: u64,
    read: usize,
}

#[async_trait]
impl BodyReader for Pieces {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        if self.read >= self.body.len() {
            return Ok(None);
        }
        let size = self.size.unwrap_or(self.body.len());
        let end = self.body.len().min(self.read + size.max(1));
        let piece = self.body[self.read..end].to_vec();
        self.read = end;
        if self.read as u64 > self.limit {
            let log = format!("the body is longer than {} bytes", self.limit);
            return Err(OutboundError::new(Reason::TooLarge, log));
        }
        Ok(Some(piece))
    }
}

#[async_trait]
impl Outbound for Recorded {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let mut request = request;
        let mut followed = 0_u8;
        loop {
            let answer = self.answer(&request)?;
            let location = answer.header("location");
            let Some(next) = redirect(&request, answer.status, location, followed)? else {
                return Ok(answer);
            };
            followed += 1;
            request = next;
        }
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        let book = self.book.lock().expect("the book");
        let found = book.records.get(&name.to_ascii_lowercase()).cloned();
        let found = found.unwrap_or_else(|| Ok(Vec::new()));
        found.map_err(|reason| OutboundError::new(reason, format!("recorded: {name}")))
    }
}
