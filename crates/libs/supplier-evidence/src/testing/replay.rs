// SPDX-License-Identifier: Apache-2.0
//! A client that answers with what a supplier answered the old code.

use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason, Redirects,
};
use ever_pinler_stable_json::canonical;
use serde_json::{Map, Value};
use url::Url;
use url::form_urlencoded::parse;

use super::old_calls::long_texts;
use crate::values::{object, text};

const FORM: &str = "application/x-www-form-urlencoded";
/// The header the client of the host sets for every plugin. The old code set it in some of its calls.
const SET_BY_THE_HOST: &str = "user-agent";

/// A request as the recording and the new code are compared: the parameters and the headers in a fixed order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    method: String,
    address: String,
    parameters: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: String,
}

impl Sent {
    fn new(method: &str, url: &Url, headers: Vec<(String, String)>, body: &Value) -> Self {
        let mut bare = url.clone();
        bare.set_query(None);
        let pairs = url.query_pairs();
        let mut parameters: Vec<(String, String)> = pairs
            .map(|(name, value)| (name.into_owned(), value.into_owned()))
            .collect();
        parameters.sort();
        // The old code left the header of a form to its client, so a recording has none.
        let mut headers = headers;
        headers.retain(|(name, value)| name != "content-type" || value != FORM);
        headers.sort();
        Self {
            method: method.to_owned(),
            address: bare.into(),
            parameters,
            headers,
            body: written(body),
        }
    }

    fn recorded(request: &Map<String, Value>) -> Self {
        let url = Url::parse(text(request.get("url"))).expect("a recorded address");
        let headers = object(request.get("headers")).iter();
        let headers = headers.filter(|(name, _)| *name != SET_BY_THE_HOST);
        let headers = headers.map(|(name, value)| (name.clone(), sent_login(text(Some(value)))));
        let body = object(request.get("body"));
        let body = body.get("json").or_else(|| body.get("text"));
        let body = body.cloned().map_or_default(long_texts);
        Self::new(text(request.get("method")), &url, headers.collect(), &body)
    }

    fn asked(request: &HttpRequest) -> Self {
        let method = serde_json::to_value(request.method).unwrap_or_default();
        let headers = request.headers.iter();
        let headers = headers.map(|(name, value)| (name.to_ascii_lowercase(), value.clone()));
        let written = String::from_utf8_lossy(&request.body.0);
        let body = match written.as_ref() {
            "" => Value::Null,
            written => serde_json::from_str(written).unwrap_or_else(|_| Value::from(written)),
        };
        Self::new(text(Some(&method)), &request.url, headers.collect(), &body)
    }
}

/// A body in one form. That of a form is compared by what its fields hold, because it writes the brackets of the stand-in
/// for a key with percent signs.
fn written(body: &Value) -> String {
    match body {
        Value::String(form) => format!("{:?}", parse(form.as_bytes()).collect::<Vec<_>>()),
        body => canonical(body),
    }
}

/// A header as it was sent. A recording shows what a login was made of, `Basic base64(<key:1>:<key:2>)`, because the
/// stand-ins for the keys would not be seen in what was sent.
fn sent_login(header: &str) -> String {
    let login = header
        .split_once("base64(")
        .and_then(|(scheme, login)| Some((scheme, login.strip_suffix(')')?)));
    match login {
        Some((scheme, login)) => format!("{scheme}{}", STANDARD.encode(login)),
        None => header.to_owned(),
    }
}

/// A recorded request with what came back.
#[derive(Debug, Clone)]
pub(crate) struct Exchange {
    sent: Sent,
    /// The answer, or nothing where the connection broke.
    answer: Option<Map<String, Value>>,
}

impl Exchange {
    pub(crate) fn read(exchange: &Value) -> Self {
        let answer = exchange.get("answer").and_then(Value::as_object);
        Self {
            sent: Sent::recorded(object(exchange.get("request"))),
            answer: answer.cloned(),
        }
    }
}

#[derive(Debug, Default)]
struct Left {
    exchanges: Vec<Exchange>,
    unknown: Vec<Sent>,
    /// The addresses of the requests that would go on to where an answer leads, with the key in them.
    followed: Vec<Url>,
}

/// Answers each recorded request once. A request that is not recorded, or is sent a second time, gets no answer and is
/// kept as a difference.
#[derive(Debug)]
pub struct Replay(Mutex<Left>);

impl Replay {
    pub(crate) fn new(exchanges: Vec<Exchange>) -> Self {
        Self(Mutex::new(Left {
            exchanges,
            ..Left::default()
        }))
    }

    /// What differs between the requests the old code sent and those that came.
    #[must_use]
    pub fn differences(&self) -> Vec<String> {
        let left = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let missing = left.exchanges.iter().map(|one| &one.sent);
        let missing = missing.map(|sent| format!("the old code also sent {sent:?}"));
        let unknown = left.unknown.iter();
        let unknown = unknown.map(|sent| format!("the old code did not send {sent:?}"));
        let followed = left.followed.iter();
        let followed = followed.map(|url| {
            let host = url.host_str().unwrap_or_default();
            format!("a request to {host} follows where an answer leads")
        });
        missing.chain(unknown).chain(followed).collect()
    }

    fn take(&self, request: &HttpRequest) -> Option<Exchange> {
        let sent = Sent::asked(request);
        let mut left = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(request.options.redirects, Redirects::Follow(_)) {
            left.followed.push(request.url.clone());
        }
        let place = left.exchanges.iter().position(|one| one.sent == sent);
        if place.is_none() {
            left.unknown.push(sent);
        }
        place.map(|place| left.exchanges.remove(place))
    }
}

struct Whole {
    body: Option<Vec<u8>>,
    limit: u64,
}

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        let body = self.body.take();
        if body
            .as_ref()
            .is_some_and(|body| body.len() as u64 > self.limit)
        {
            return Err(OutboundError::new(
                Reason::TooLarge,
                "the recorded body is too long",
            ));
        }
        Ok(body)
    }
}

#[async_trait]
impl Outbound for Replay {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let unknown =
            || OutboundError::new(Reason::ConnectionRefused, "no such request was recorded");
        let exchange = self.take(&request).ok_or_else(unknown)?;
        let broke =
            || OutboundError::new(Reason::ConnectionClosed, "the recorded connection broke");
        let answer = exchange.answer.ok_or_else(broke)?;
        let status = answer.get("status").and_then(Value::as_u64).unwrap_or(200);
        let headers = object(answer.get("headers")).iter();
        let headers = headers.map(|(name, value)| (name.clone(), text(Some(value)).to_owned()));
        let body = match answer.get("json") {
            Some(json) => long_texts(json.clone()).to_string(),
            None => text(answer.get("text").cloned().map(long_texts).as_ref()).to_owned(),
        };
        Ok(HttpStream {
            status: u16::try_from(status).expect("a status"),
            url: request.url,
            headers: headers.collect(),
            body: Box::new(Whole {
                body: Some(body.into_bytes()),
                limit: request.options.max_bytes,
            }),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::outbound::{Bytes, Method};
    use serde_json::json;

    use super::*;

    #[test]
    fn a_login_is_compared_as_it_was_sent() {
        let recorded = json!({
            "method": "GET",
            "url": "https://api.example.com/a?b=2&a=1",
            "headers": { "authorization": "Basic base64(<key:1>:<key:2>)", "accept": "text/plain" },
        });
        let url = Url::parse("https://api.example.com/a?a=1&b=2").expect("an address");
        let login = format!("Basic {}", STANDARD.encode("<key:1>:<key:2>"));
        let request = HttpRequest::get(url)
            .header("Accept", "text/plain")
            .header("Authorization", login);
        assert_eq!(
            Sent::recorded(object(Some(&recorded))),
            Sent::asked(&request)
        );
        assert_eq!(sent_login("Bearer <key:1>"), "Bearer <key:1>");
    }

    #[test]
    fn a_form_is_compared_by_what_its_fields_hold() {
        let recorded = |form: &str| {
            let request = json!({
                "method": "POST",
                "url": "https://api.example.com/token",
                "headers": {},
                "body": { "text": form },
            });
            Sent::recorded(object(Some(&request)))
        };
        let url = Url::parse("https://api.example.com/token").expect("an address");
        let mut request = HttpRequest::new(Method::Post, url).header("content-type", FORM);
        request.body = Bytes(b"kind=refresh&token=%3Ckey%3A1%3E".to_vec());
        let asked = Sent::asked(&request);
        assert_eq!(asked, recorded("kind=refresh&token=<key:1>"));
        assert_ne!(asked, recorded("kind=refresh&token=<key:2>"));
        assert_ne!(asked, recorded("token=<key:1>"));
    }
}
