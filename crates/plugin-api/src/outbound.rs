// SPDX-License-Identifier: Apache-2.0
//! Calls to other servers. The host keeps the client; a plugin, a module and a library ask for a call through
//! [`Outbound`], and the host checks the address, the size and the time of each one.

use std::borrow::Cow;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::WorkspaceId;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use url::Url;

mod redirect;

pub use redirect::redirect;

/// Bytes that travel as base64 text in JSON.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bytes(pub Vec<u8>);

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD
            .decode(text)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Bytes {
    fn schema_name() -> Cow<'static, str> {
        "Bytes".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "contentEncoding": "base64" })
    }
}

/// The method of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    /// Reads.
    Get,
    /// Reads the headers alone.
    Head,
    /// Sends.
    Post,
    /// Replaces.
    Put,
    /// Changes a part.
    Patch,
    /// Removes.
    Delete,
}

/// What happens when the other server answers with another address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Redirects {
    /// The call fails with [`Reason::RedirectRefused`].
    Refuse,
    /// The answer that holds the other address is given back as it is.
    Return,
    /// Up to so many are followed, each address checked like the first one.
    Follow(u8),
}

/// A queue for name lookups. Calls that name the same gate share its places, so a name server that never answers holds
/// up these calls and no others.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct LookupGate {
    /// The name that calls share.
    pub name: String,
    /// How many lookups run at once.
    pub places: u16,
    /// The longest wait for a place and the lookup together.
    pub wait_ms: u64,
}

/// A host a plugin may call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AllowedHost {
    /// The name of the host in lower case.
    pub name: String,
    /// Whether every name below it is meant too.
    pub below: bool,
    /// Whether the operator named it in the environment. Such a host may be inside a private network.
    pub by_operator: bool,
}

impl AllowedHost {
    /// Whether a call to `host` is allowed by this entry.
    #[must_use]
    pub fn covers(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        let is_below = || {
            let start = host.strip_suffix(self.name.as_str());
            start.is_some_and(|start| start.ends_with('.'))
        };
        host == self.name || (self.below && is_below())
    }
}

/// The limits of one call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct CallOptions {
    /// The longest wait for the whole answer. The lookup of the name counts.
    pub timeout_ms: u64,
    /// The longest body that is read. A longer one is [`Reason::TooLarge`].
    pub max_bytes: u64,
    /// What happens with redirects.
    pub redirects: Redirects,
    /// Whether only the ports 80 and 443 are allowed, as for pages of other sites.
    pub web_ports_only: bool,
    /// A queue of its own for the name lookup.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lookup_gate: Option<LookupGate>,
    /// Asks for an address inside a private network. The host allows it only where the operator did.
    pub private_network: bool,
    /// The hosts this call may reach, the ones it is led to included. None: any public host. The host of a plugin
    /// writes its grant here, whatever the plugin wrote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_hosts: Option<Vec<AllowedHost>>,
    /// The workspace the call is made for, which the host of a plugin writes as well. One workspace takes only a part of
    /// the places for name lookups, so a name server that never answers holds up nobody else. None: the installation
    /// itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<WorkspaceId>,
}

impl Default for CallOptions {
    /// 30 seconds, 64 MB, redirects given back, any port, public addresses only.
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            max_bytes: 64 * 1024 * 1024,
            redirects: Redirects::Return,
            web_ports_only: false,
            lookup_gate: None,
            private_network: false,
            allowed_hosts: None,
            workspace: None,
        }
    }
}

/// Why no answer came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The name does not exist.
    NameNotFound,
    /// The name could not be looked up now.
    NameNotResolved,
    /// The address took no connection, or the connection ended before the request was sent.
    ConnectionRefused,
    /// No connection was made in time, so nothing was sent.
    ConnectionTimedOut,
    /// The host has as much open for this workspace as it may, so nothing was sent. It says nothing about the other side.
    NoPlace,
    /// The connection was closed before the answer was complete. The request may have arrived.
    ConnectionClosed,
    /// The answer took too long. The request may have arrived.
    TimedOut,
    /// The certificate has ended.
    CertificateExpired,
    /// The certificate is for another name.
    CertificateForAnotherName,
    /// The certificate is signed by nobody known.
    CertificateNotVerified,
    /// The certificate is signed by itself.
    CertificateSelfSigned,
    /// The name leads into a private network.
    AddressNotPublic,
    /// The port is not one of the web.
    PortNotAllowed,
    /// The address is no `http` or `https` address.
    SchemeNotAllowed,
    /// The operator did not allow this host for this part.
    HostNotGranted,
    /// The body is longer than the limit.
    TooLarge,
    /// The answer leads to another address, and the call follows none.
    RedirectRefused,
    /// The answers lead on and on.
    TooManyRedirects,
    /// The request cannot be sent as it is, for example with a line break in a header.
    RequestNotValid,
    /// Something else. The request may have arrived.
    Other,
}

impl Reason {
    /// Whether no connection was made that the request could go out on. The other side knows nothing of the call, so it
    /// can be made again later.
    #[must_use]
    pub const fn reached_nobody(self) -> bool {
        matches!(
            self,
            Self::NameNotFound
                | Self::NameNotResolved
                | Self::ConnectionRefused
                | Self::ConnectionTimedOut
                | Self::CertificateExpired
                | Self::CertificateForAnotherName
                | Self::CertificateNotVerified
                | Self::CertificateSelfSigned
        )
    }
}

/// A call without an answer. `?` turns it into a [`CallError`] inside an operation of a contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, thiserror::Error)]
#[error("{log}")]
pub struct OutboundError {
    /// Why, for code that words it for a person.
    pub reason: Reason,
    /// What happened, for the log. It names the host and never a key.
    pub log: String,
}

impl OutboundError {
    /// A call without an answer.
    #[must_use]
    pub fn new(reason: Reason, log: impl Into<String>) -> Self {
        Self {
            reason,
            log: log.into(),
        }
    }
}

impl From<OutboundError> for CallError {
    fn from(error: OutboundError) -> Self {
        match error.reason {
            Reason::HostNotGranted => Self::halt("host_not_granted", error.log),
            Reason::NameNotResolved | Reason::ConnectionRefused | Reason::ConnectionTimedOut => {
                Self::retry("not_reached", error.log)
            }
            Reason::NoPlace => Self::retry("no_place", error.log).wait(60),
            Reason::ConnectionClosed | Reason::TimedOut => Self::answer_lost(error.log),
            // Nothing says whether the other side got it, and another try would end the same way.
            Reason::TooLarge | Reason::Other => Self::outcome_unknown(error.log),
            _ => Self::permanent("not_reached", error.log),
        }
    }
}

/// A request to another server.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HttpRequest {
    /// The method.
    pub method: Method,
    /// The address.
    pub url: Url,
    /// The headers, in their order.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// The body.
    #[serde(default)]
    pub body: Bytes,
    /// The limits.
    #[serde(default)]
    pub options: CallOptions,
}

impl HttpRequest {
    /// A request without headers and body.
    #[must_use]
    pub fn new(method: Method, url: Url) -> Self {
        Self {
            method,
            url,
            headers: Vec::new(),
            body: Bytes::default(),
            options: CallOptions::default(),
        }
    }

    /// A request that reads.
    #[must_use]
    pub fn get(url: Url) -> Self {
        Self::new(Method::Get, url)
    }

    /// Adds a header.
    #[must_use]
    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }

    /// Sends this value as JSON.
    #[must_use]
    pub fn json(mut self, value: &serde_json::Value) -> Self {
        self.body = Bytes(value.to_string().into_bytes());
        self.header("content-type", "application/json")
    }

    /// With these limits.
    #[must_use]
    pub fn options(mut self, options: CallOptions) -> Self {
        self.options = options;
        self
    }
}

/// Method, host and path. Headers, query and body can hold a key and are left out.
impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let host = self.url.host_str().unwrap_or_default();
        write!(formatter, "{:?} {host}{}", self.method, self.url.path())
    }
}

/// The whole answer of another server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HttpAnswer {
    /// The status.
    pub status: u16,
    /// The address that answered, after redirects.
    pub url: Url,
    /// The headers, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Bytes,
}

impl HttpAnswer {
    /// The first header of this name, written in lower case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// Whether the status is one of success.
    #[must_use]
    pub const fn is_success(&self) -> bool {
        self.status >= 200 && self.status < 300
    }

    /// The body as text. Bytes that are no text are replaced.
    #[must_use]
    pub fn text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.body.0)
    }
}

fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(header, _)| header.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Reads a body piece by piece.
#[async_trait]
pub trait BodyReader: Send {
    /// The next piece, or nothing at the end.
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError>;
}

/// An answer whose body is read as it arrives.
pub struct HttpStream {
    /// The status.
    pub status: u16,
    /// The address that answered, after redirects.
    pub url: Url,
    /// The headers, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Box<dyn BodyReader>,
}

impl HttpStream {
    /// The first header of this name, written in lower case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// Waits for the whole body.
    pub async fn collect(mut self) -> Result<HttpAnswer, OutboundError> {
        let mut body = Vec::new();
        while let Some(piece) = self.body.next().await? {
            body.extend_from_slice(&piece);
        }
        Ok(HttpAnswer {
            status: self.status,
            url: self.url,
            headers: self.headers,
            body: Bytes(body),
        })
    }
}

/// Where an address leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeadsTo {
    /// To public addresses alone.
    Public,
    /// Into a network the operator opened.
    OwnNetwork,
}

/// The guarded client. Any status is an answer; an error means that no answer came, or that the call was not allowed.
#[async_trait]
pub trait Outbound: Send + Sync {
    /// Sends a request and gives back the answer as soon as its headers are there.
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError>;

    /// Sends a request and waits for the whole answer.
    async fn send(&self, request: HttpRequest) -> Result<HttpAnswer, OutboundError> {
        self.open(request).await?.collect().await
    }

    /// The text records of a name, for a site that proves who owns it.
    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError>;

    /// Looks up where a call to this address would go, and sends nothing. What refuses the call refuses this too.
    ///
    /// It is for an address somebody saves, so that they learn at once that it cannot be used. It is no permission for
    /// later: a name can lead elsewhere by then, so every call looks again.
    async fn look_up(&self, url: &Url, options: &CallOptions) -> Result<LeadsTo, OutboundError> {
        let _ = options;
        let host = url.host_str().unwrap_or_default();
        let log = format!("{host}: this client calls and cannot only look");
        Err(OutboundError::new(Reason::Other, log))
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;

    use super::*;

    #[test]
    fn a_printed_request_shows_no_key() {
        let url = Url::parse("https://api.example.com/search?api_key=made-up-key").expect("a url");
        let request = HttpRequest::get(url).header("authorization", "Bearer made-up-key");
        assert_eq!(format!("{request:?}"), "Get api.example.com/search");
    }

    #[test]
    fn an_allowed_host_covers_names_below_it_only_when_it_says_so() {
        let host = |below| AllowedHost {
            name: "example.com".into(),
            below,
            by_operator: false,
        };
        assert!(host(false).covers("Example.com"));
        assert!(!host(false).covers("api.example.com"));
        assert!(host(true).covers("api.example.com"));
        assert!(!host(true).covers("badexample.com"));
        assert!(!host(true).covers("example.com.test"));
    }

    #[test]
    fn a_failed_call_says_whether_another_try_makes_sense() {
        let kind = |reason| CallError::from(OutboundError::new(reason, "api.example.com")).kind;
        assert_eq!(kind(Reason::TimedOut), Failure::Retry);
        assert_eq!(kind(Reason::ConnectionRefused), Failure::Retry);
        assert_eq!(kind(Reason::ConnectionTimedOut), Failure::Retry);
        assert_eq!(kind(Reason::NoPlace), Failure::Retry);
        assert_eq!(kind(Reason::RequestNotValid), Failure::Permanent);
        assert_eq!(kind(Reason::Other), Failure::Permanent);
        assert_eq!(kind(Reason::NameNotFound), Failure::Permanent);
        assert_eq!(kind(Reason::HostNotGranted), Failure::Halt);
    }

    #[test]
    fn a_reason_says_whether_anyone_was_reached() {
        let nobody = [
            Reason::NameNotFound,
            Reason::ConnectionTimedOut,
            Reason::CertificateSelfSigned,
        ];
        assert!(nobody.into_iter().all(Reason::reached_nobody));
        let others = [Reason::TimedOut, Reason::Other, Reason::HostNotGranted];
        assert!(!others.into_iter().any(Reason::reached_nobody));
    }

    #[test]
    fn a_request_survives_json() {
        let url = Url::parse("https://api.example.com/").expect("a url");
        let request =
            HttpRequest::new(Method::Post, url).json(&serde_json::json!({ "q": "caf\u{e9}" }));
        let text = serde_json::to_string(&request).expect("a request");
        assert!(text.contains("\"POST\""), "{text}");
        let back: HttpRequest = serde_json::from_str(&text).expect("the same request");
        assert_eq!(back, request);
    }
}
