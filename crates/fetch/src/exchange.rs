// SPDX-License-Identifier: Apache-2.0
//! One request and its answer on a connection that stands.

use ever_pinler_core::async_trait;
use ever_pinler_plugin_api::outbound::{BodyReader, HttpRequest, Method, OutboundError, Reason};
use futures_util::TryFutureExt as _;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt as _, Full};
use hyper::body::{Bytes, Incoming};
use hyper::client::conn::http1;
use hyper::header::{
    ACCEPT, ACCEPT_ENCODING, ACCEPT_LANGUAGE, CONNECTION, CONTENT_LENGTH, HOST, HeaderMap,
    HeaderName, HeaderValue, TRANSFER_ENCODING, USER_AGENT,
};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use tokio::time::{Instant, timeout_at};
use tokio_util::task::AbortOnDropHandle;
use tower::{ServiceExt as _, service_fn};
use tower_http::decompression::Decompression;
use url::{Position, Url};

use crate::connection::Wire;

type AnyError = Box<dyn std::error::Error + Send + Sync>;
type SentBody = Full<Bytes>;

/// How Pinler names itself to other servers.
pub const PINLER_AGENT: &str = "EverPinler/0.1";

/// What a request carries when its caller says nothing else.
const DEFAULTS: [(HeaderName, &str); 4] = [
    (USER_AGENT, PINLER_AGENT),
    (ACCEPT, "*/*"),
    (ACCEPT_LANGUAGE, "*"),
    (ACCEPT_ENCODING, "br, gzip"),
];
/// What belongs to the connection. The client writes these itself, so a caller cannot name another host than the one
/// that was checked.
const OWN: [HeaderName; 4] = [HOST, CONNECTION, CONTENT_LENGTH, TRANSFER_ENCODING];
const MOST_HEADERS: usize = 256;

/// The request as it is sent. A header that cannot be sent is named without its value.
pub(crate) fn prepare(request: &HttpRequest) -> Result<Request<SentBody>, OutboundError> {
    let host = request.url.host_str().unwrap_or_default();
    let wrong = |what: &str| {
        OutboundError::new(
            Reason::RequestNotValid,
            format!("{host}: {what} cannot be sent"),
        )
    };
    let path = &request.url[Position::BeforePath..Position::AfterQuery];
    let mut prepared = Request::builder()
        .method(method(request.method))
        .uri(path)
        .body(Full::new(Bytes::from(request.body.0.clone())))
        .map_err(|_| wrong("this address"))?;
    let headers = prepared.headers_mut();
    let own_name = HeaderValue::from_str(&host_header(&request.url));
    headers.insert(HOST, own_name.map_err(|_| wrong("this host"))?);
    headers.insert(CONNECTION, HeaderValue::from_static("close"));
    for (name, value) in &request.headers {
        let wrong = || wrong(&format!("the header {name:?}"));
        let key = HeaderName::from_bytes(name.as_bytes()).map_err(|_| wrong())?;
        if OWN.contains(&key) {
            continue;
        }
        let value = HeaderValue::from_str(value).map_err(|_| wrong())?;
        headers.append(key, value);
    }
    for (name, value) in DEFAULTS {
        headers
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    }
    let sends = matches!(request.method, Method::Post | Method::Put | Method::Patch);
    if sends && request.body.0.is_empty() {
        headers.insert(CONTENT_LENGTH, HeaderValue::from_static("0"));
    }
    Ok(prepared)
}

const fn method(method: Method) -> hyper::Method {
    match method {
        Method::Get => hyper::Method::GET,
        Method::Head => hyper::Method::HEAD,
        Method::Post => hyper::Method::POST,
        Method::Put => hyper::Method::PUT,
        Method::Patch => hyper::Method::PATCH,
        Method::Delete => hyper::Method::DELETE,
    }
}

fn host_header(url: &Url) -> String {
    url[Position::BeforeHost..Position::AfterPort].to_owned()
}

/// An answer whose body is still on its way.
pub(crate) struct Arrived {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Pieces,
}

/// Sends the request. From here on it may have left, unless the client got it back.
pub(crate) async fn exchange(
    wire: Box<dyn Wire>,
    request: Request<SentBody>,
    limits: Limits,
) -> Result<Arrived, OutboundError> {
    let host = limits.host.clone();
    let opened = http1::Builder::new()
        .ignore_invalid_headers_in_responses(true)
        .max_headers(MOST_HEADERS)
        .handshake(TokioIo::new(wire))
        .await;
    let not_sent = |error: &hyper::Error| {
        OutboundError::new(Reason::ConnectionRefused, format!("{host}: {error}"))
    };
    let (mut sender, connection) = opened.map_err(|error| not_sent(&error))?;
    // Its errors reach the caller through the answer and its body.
    let running = AbortOnDropHandle::new(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let is_head = request.method() == hyper::Method::HEAD;
    let send = service_fn(|request| {
        let sent = sender.try_send_request(request);
        let answered = sent.map_err(|refused| match refused.message() {
            Some(_) => not_sent(refused.error()),
            None => lost(&host, refused.error()),
        });
        answered.map_ok(|answer| without_empty_packing(answer, is_head))
    });
    let answer = Decompression::new(send).oneshot(request).await?;
    let (head, body) = answer.into_parts();
    Ok(Arrived {
        status: head.status.as_u16(),
        headers: readable(&head.headers),
        body: Pieces {
            body: body.boxed_unsync(),
            left: limits.max_bytes,
            limits,
            _running: running,
        },
    })
}

/// An answer that has no body by its nature says how it would be packed, and nothing can be unpacked from it.
fn without_empty_packing(mut answer: Response<Incoming>, is_head: bool) -> Response<Incoming> {
    if is_head || matches!(answer.status().as_u16(), 204 | 304) {
        answer.headers_mut().remove(hyper::header::CONTENT_ENCODING);
    }
    answer
}

/// Text in the encoding of today, else in the one headers once had.
fn readable(headers: &HeaderMap) -> Vec<(String, String)> {
    let read = |value: &HeaderValue| match std::str::from_utf8(value.as_bytes()) {
        Ok(text) => text.to_owned(),
        Err(_) => value.as_bytes().iter().copied().map(char::from).collect(),
    };
    let headers = headers.iter();
    headers
        .map(|(name, value)| (name.as_str().to_owned(), read(value)))
        .collect()
}

/// The limits of one call that still count while its body arrives.
#[derive(Debug, Clone)]
pub(crate) struct Limits {
    pub(crate) host: String,
    pub(crate) deadline: Instant,
    pub(crate) max_bytes: u64,
}

/// The body of an answer. The connection ends with it.
pub(crate) struct Pieces {
    body: UnsyncBoxBody<Bytes, AnyError>,
    left: u64,
    limits: Limits,
    _running: AbortOnDropHandle<()>,
}

#[async_trait]
impl BodyReader for Pieces {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        loop {
            let frame = timeout_at(self.limits.deadline, self.body.frame()).await;
            let frame = frame.map_err(|_| too_late(&self.limits.host))?;
            let Some(frame) = frame else {
                return Ok(None);
            };
            let frame = frame.map_err(|error| unread(&self.limits.host, &error))?;
            let Ok(piece) = frame.into_data() else {
                continue;
            };
            self.left = self.take(piece.len())?;
            return Ok(Some(piece.into()));
        }
    }
}

impl Pieces {
    /// What is left of the limit after this many bytes.
    fn take(&self, bytes: usize) -> Result<u64, OutboundError> {
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.left.checked_sub(bytes).ok_or_else(|| {
            let Limits {
                host, max_bytes, ..
            } = &self.limits;
            let log = format!("{host}: The site answered with more than {max_bytes} bytes.");
            OutboundError::new(Reason::TooLarge, log)
        })
    }
}

pub(crate) fn too_late(host: &str) -> OutboundError {
    let log = format!("{host}: The site did not answer in time.");
    OutboundError::new(Reason::TimedOut, log)
}

fn unread(host: &str, error: &AnyError) -> OutboundError {
    match error.downcast_ref::<hyper::Error>() {
        Some(error) => lost(host, error),
        None => OutboundError::new(
            Reason::Other,
            format!("{host}: the body is broken: {error}"),
        ),
    }
}

/// The request may have arrived, and no whole answer came.
fn lost(host: &str, error: &hyper::Error) -> OutboundError {
    let source = std::error::Error::source(error);
    let wire = source.and_then(|source| source.downcast_ref::<std::io::Error>());
    let has_ended = error.is_closed() || error.is_canceled() || error.is_incomplete_message();
    let reason = if has_ended || wire.is_some() {
        Reason::ConnectionClosed
    } else {
        Reason::Other
    };
    let cause = source.map(|source| format!(": {source}"));
    let cause = cause.unwrap_or_default();
    OutboundError::new(reason, format!("{host}: {error}{cause}"))
}
