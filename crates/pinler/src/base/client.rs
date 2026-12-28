// SPDX-License-Identifier: Apache-2.0
//! The way to the server: one request, its answer, and the few cases in which a request is sent again.

use std::fmt;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use ever_pinler_core::secret::Secret;
use rustls::crypto::CryptoProvider;
use serde_json::Value;
use ureq::http::{Method, Request as HttpRequest, Response, StatusCode};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Error};
use url::Url;

use super::answer::{Answer, Sender, not_signed_in, refusal};
use super::failure::{Failure, Kind, Outcome};
use super::settings::is_safe_for_keys;

/// The header that names a workspace.
pub(crate) const WORKSPACE: &str = "X-Pinler-Workspace";
/// The header that lets the server recognise a request it has seen.
pub(crate) const REQUEST_KEY: &str = "Idempotency-Key";
/// What the program calls itself.
pub(crate) const USER_AGENT: &str = concat!("pinler-cli/", env!("CARGO_PKG_VERSION"));

const CONNECT: Duration = Duration::from_secs(10);
/// Some checks read many pages before they answer.
const WHOLE: Duration = Duration::from_secs(180);
const MOST_BYTES: u64 = 64 * 1024 * 1024;
/// The waits before a request that is safe to repeat is sent again.
const AGAIN: [Duration; 2] = [Duration::from_millis(400), Duration::from_millis(1500)];
/// The longest wait the server may ask for that the program sits out by itself.
const PATIENCE: u64 = 20;

/// One request.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Request {
    /// The method.
    pub(crate) method: Method,
    /// The path, from `/v1` on, with its values filled in.
    pub(crate) path: String,
    /// The query, in its order.
    pub(crate) query: Vec<(String, String)>,
    /// Headers the operation takes.
    pub(crate) headers: Vec<(String, String)>,
    /// The document it sends.
    pub(crate) body: Option<Value>,
}

impl Request {
    /// A request without a query and a body.
    pub(crate) fn new(method: Method, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    }

    /// Reads something.
    pub(crate) fn get(path: impl Into<String>) -> Self {
        Self::new(Method::GET, path)
    }

    /// Sends a document along.
    pub(crate) fn with_body(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }

    /// Adds a value to the query.
    pub(crate) fn query(mut self, name: &str, value: impl Into<String>) -> Self {
        self.query.push((name.to_owned(), value.into()));
        self
    }

    /// Adds a header.
    pub(crate) fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }

    /// Whether sending it twice does nothing more than sending it once.
    fn is_safe_to_repeat(&self) -> bool {
        let has_key = self
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(REQUEST_KEY));
        self.method == Method::GET || has_key
    }
}

/// How the program signs in.
#[derive(Clone)]
pub(crate) struct Credential {
    /// The key.
    pub(crate) key: Secret,
    /// The workspace to name.
    pub(crate) workspace: Option<String>,
}

/// A connection to one server.
#[derive(Clone)]
pub(crate) struct Client {
    agent: Agent,
    server: Url,
    credential: Option<Credential>,
}

impl fmt::Debug for Client {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Client({})", self.server)
    }
}

impl Client {
    /// A client of `server`. A key is not sent over an open line unless the person allows it.
    pub(crate) fn new(
        server: Url,
        credential: Option<Credential>,
        open_line: bool,
    ) -> Outcome<Self> {
        if credential.is_some() && !open_line && !is_safe_for_keys(&server) {
            let what = format!("{server} is not encrypted, so your key is not sent there.");
            return Err(Failure::usage(what).next(
                "Use the https address. In a network you trust, set PINLER_ALLOW_HTTP=true.",
            ));
        }
        Ok(Self {
            agent: agent(WHOLE),
            server,
            credential,
        })
    }

    /// The server.
    pub(crate) const fn server(&self) -> &Url {
        &self.server
    }

    /// Whether requests carry a key.
    pub(crate) const fn has_key(&self) -> bool {
        self.credential.is_some()
    }

    /// The key and the workspace, when there is a key.
    pub(crate) const fn credential(&self) -> Option<&Credential> {
        self.credential.as_ref()
    }

    /// A failure when there is no key.
    pub(crate) fn needs_key(&self) -> Outcome {
        if self.has_key() {
            return Ok(());
        }
        Err(not_signed_in())
    }

    /// The whole address of a path on this server.
    pub(crate) fn address(&self, path: &str, query: &[(String, String)]) -> Url {
        let mut address = self.server.clone();
        let base = address.path().trim_end_matches('/').to_owned();
        address.set_path(&format!("{base}{path}"));
        if !query.is_empty() {
            address.query_pairs_mut().extend_pairs(query);
        }
        address
    }

    /// Sends a request and gives the document of its answer.
    pub(crate) fn document(&self, request: &Request) -> Outcome<Value> {
        self.send(request)?.json()
    }

    /// Sends a request. An answer that is no success is a failure.
    pub(crate) fn send(&self, request: &Request) -> Outcome<Answer> {
        let answer = self.ask(request)?;
        if answer.is_success() {
            return Ok(answer);
        }
        Err(refusal(&answer, self.sender()))
    }

    const fn sender(&self) -> Sender {
        if self.has_key() {
            Sender::Key
        } else {
            Sender::Nobody
        }
    }

    /// Sends a request and gives whatever came back, a refusal too.
    pub(crate) fn ask(&self, request: &Request) -> Outcome<Answer> {
        let mut waits = AGAIN.iter();
        loop {
            let outcome = self.once(request);
            let Some(pause) = pause_after(&outcome, request, &mut waits) else {
                return outcome;
            };
            thread::sleep(pause);
        }
    }

    fn once(&self, request: &Request) -> Outcome<Answer> {
        let address = self.address(&request.path, &request.query);
        let mut building = HttpRequest::builder()
            .method(request.method.clone())
            .uri(address.as_str())
            .header("Accept", "application/json, */*;q=0.5");
        if let Some(credential) = &self.credential {
            let bearer = format!("Bearer {}", credential.key.reveal());
            building = building.header("Authorization", bearer);
            if let Some(workspace) = &credential.workspace {
                building = building.header(WORKSPACE, workspace);
            }
        }
        for (name, value) in &request.headers {
            building = building.header(name, value);
        }
        let sent = match &request.body {
            Some(body) => {
                let whole = building
                    .header("Content-Type", "application/json")
                    .body(body.to_string());
                self.agent.run(whole.map_err(|_| unsendable())?)
            }
            None => self.agent.run(building.body(()).map_err(|_| unsendable())?),
        };
        sent.and_then(read)
            .map_err(|error| unreachable(&self.server, &error))
    }
}

/// How long to wait before the request is sent once more. None: it is not.
fn pause_after<'a>(
    outcome: &Outcome<Answer>,
    request: &Request,
    waits: &mut impl Iterator<Item = &'a Duration>,
) -> Option<Duration> {
    if !request.is_safe_to_repeat() {
        return None;
    }
    let answer = match outcome {
        Err(failure) if failure.kind == Kind::Server => return waits.next().copied(),
        Err(_) => return None,
        Ok(answer) => answer,
    };
    let may_pass = match answer.status {
        429 => true,
        // What stands between the program and the server fails with a page. Pinler says in JSON what is wrong.
        502..=504 => !matches!(answer.body, super::answer::Body::Json(_)),
        _ => false,
    };
    if !may_pass {
        return None;
    }
    let pause = waits.next()?;
    match answer.retry_after() {
        Some(seconds) if seconds > PATIENCE => None,
        Some(seconds) => Some(Duration::from_secs(seconds).max(*pause)),
        None if answer.status == 429 => None,
        None => Some(*pause),
    }
}

/// The one library for encryption in Pinler.
#[expect(
    deprecated,
    reason = "the other library needs a C toolchain on every platform Pinler is built for"
)]
fn encryption() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// The HTTP client. It follows no redirect, because a key must not travel on.
pub(crate) fn agent(whole: Duration) -> Agent {
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(encryption())
        .build();
    let config = Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent(USER_AGENT)
        .timeout_connect(Some(CONNECT))
        .timeout_global(Some(whole))
        .tls_config(tls)
        .build();
    config.new_agent()
}

/// Reads an answer to its end.
pub(crate) fn read(mut answer: Response<ureq::Body>) -> Result<Answer, Error> {
    let headers = answer.headers().iter().filter_map(|(name, value)| {
        let value = value.to_str().ok()?;
        Some((name.as_str().to_owned(), value.to_owned()))
    });
    let headers = headers.collect();
    let has_body = answer.status() != StatusCode::NO_CONTENT;
    let text = if has_body {
        let body = answer.body_mut().with_config().limit(MOST_BYTES);
        body.lossy_utf8(true).read_to_string()?
    } else {
        String::new()
    };
    Ok(Answer::new(answer.status().as_u16(), headers, text))
}

fn unsendable() -> Failure {
    Failure::usage("A value holds a character that cannot be sent.")
        .next("Remove line breaks and control characters from keys, names and headers.")
}

/// Why nothing came back.
pub(crate) fn unreachable(server: &Url, error: &Error) -> Failure {
    let place = server.host_str().unwrap_or_default();
    let failure = match error {
        Error::HostNotFound => Failure::new(Kind::Server, format!("{place} was not found."))
            .next("Check the address and your connection to the internet."),
        Error::Timeout(_) => Failure::new(Kind::Server, format!("{place} did not answer in time."))
            .next("Try again. If it goes on, check your connection."),
        Error::Tls(_) | Error::Rustls(_) => Failure::new(
            Kind::Server,
            format!("The connection to {place} is not safe: its certificate was not accepted."),
        )
        .next(
            "Check the address, the clock of this computer and the certificates your network uses.",
        ),
        Error::Io(_) | Error::ConnectionFailed => {
            Failure::new(Kind::Server, format!("{server} cannot be reached."))
                .next("Check that the server runs, the address, and your connection.")
        }
        Error::Protocol(_) | Error::BodyExceedsLimit(_) => Failure::new(
            Kind::Server,
            format!("{place} broke off in the middle of its answer."),
        )
        .next("Try again."),
        _ => Failure::new(Kind::Server, format!("The request to {place} failed."))
            .next("Check the address of the server and the proxy settings of this computer."),
    };
    failure.with("reason", error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(server: &str) -> Client {
        let server = super::super::settings::server_address(server).expect("an address");
        Client::new(server, None, false).expect("a client")
    }

    #[test]
    fn an_address_keeps_the_folder_of_the_server() {
        let query = vec![("q".to_owned(), "a b&c".to_owned())];
        let address = client("https://example.com/pinler").address("/v1/projects", &query);
        assert_eq!(
            address.as_str(),
            "https://example.com/pinler/v1/projects?q=a+b%26c"
        );
    }

    #[test]
    fn a_key_is_not_sent_over_an_open_line() {
        let server: Url = "http://api.example.com".parse().expect("an address");
        let credential = Some(Credential {
            key: Secret::new("made-up"),
            workspace: None,
        });
        let refused = Client::new(server.clone(), credential.clone(), false);
        assert_eq!(refused.expect_err("an open line").kind, Kind::Usage);
        assert!(Client::new(server, credential, true).is_ok());
    }

    #[test]
    fn only_a_request_that_is_safe_is_repeated() {
        let answer = || Ok(Answer::new(503, Vec::new(), "<html>busy</html>".to_owned()));
        let get = Request::get("/v1/projects");
        let start = Request::new(Method::POST, "/v1/projects/1/runs");
        let keyed = start.clone().header(REQUEST_KEY, "one");
        let pause = |request: &Request| pause_after(&answer(), request, &mut AGAIN.iter());
        assert!(pause(&get).is_some());
        assert!(pause(&keyed).is_some());
        assert_eq!(pause(&start), None);
        assert_eq!(pause_after(&answer(), &get, &mut [].iter()), None);
    }

    #[test]
    fn a_long_wait_is_left_to_the_person() {
        let limited = |seconds: &str| {
            let headers = vec![("retry-after".to_owned(), seconds.to_owned())];
            Ok(Answer::new(429, headers, "{}".to_owned()))
        };
        let get = Request::get("/v1/usage");
        assert_eq!(
            pause_after(&limited("3"), &get, &mut AGAIN.iter()),
            Some(Duration::from_secs(3))
        );
        assert_eq!(pause_after(&limited("600"), &get, &mut AGAIN.iter()), None);
    }
}
