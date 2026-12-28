// SPDX-License-Identifier: Apache-2.0
//! The made-up web of the recorded cases, behind the contract of the guarded client. Time moves only when an answer
//! takes some.

use std::collections::HashMap;
use std::future::poll_fn;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::Poll;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_crawler::Clock;
use ever_pinler_page_checks::Checks;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use serde::Deserialize;
use tokio::runtime::Builder;
use tokio::time::{Instant, sleep};
use url::{Host, Url};

/// The size of the pieces a body arrives in.
const PIECE: usize = 16_384;
const ANSWER_TIMEOUT: Duration = Duration::from_secs(12);
const LOOKUP_WAIT: Duration = Duration::from_secs(10);
/// The body limits the old requests had. A page has the usual one, which the old requests did not name.
const PAGE_BYTES: u64 = 2_000_000;
const SITEMAP_BYTES: u64 = 10_000_000;

#[derive(Deserialize)]
struct WebFile {
    names: HashMap<String, Name>,
    otherwise: Route,
    routes: HashMap<String, Route>,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum Name {
    Addresses(Vec<IpAddr>),
    Fails(String),
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Route {
    Fails {
        failure: String,
    },
    Answers {
        status: u16,
        headers: Headers,
        body: Body,
        #[serde(default, rename = "delayMs")]
        delay_ms: u64,
    },
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Headers {
    ByName(HashMap<String, String>),
    Pairs(Vec<(String, String)>),
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Body {
    Text(String),
    Pieces {
        pieces: Vec<Piece>,
    },
    Bytes {
        base64: String,
    },
    /// A long text of an old test, of which only the size is recorded.
    Shortened {
        length: usize,
    },
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Piece {
    Once(String),
    Often(String, usize),
    /// `before` with the numbers from 0, and `between` two of them.
    Numbered {
        count: usize,
        before: String,
        between: String,
    },
}

impl Body {
    fn bytes(&self) -> Vec<u8> {
        match self {
            Self::Text(text) => text.clone().into_bytes(),
            Self::Pieces { pieces } => {
                let written = pieces.iter().map(|piece| match piece {
                    Piece::Once(text) => text.clone(),
                    Piece::Often(text, times) => text.repeat(*times),
                    Piece::Numbered {
                        count,
                        before,
                        between,
                    } => {
                        let numbered = (0..*count).map(|number| format!("{before}{number}"));
                        numbered.collect::<Vec<_>>().join(between)
                    }
                });
                written.collect::<String>().into_bytes()
            }
            Self::Bytes { base64 } => STANDARD.decode(base64).expect("bytes"),
            Self::Shortened { length } => {
                let page = page_of_sixty_links();
                assert_eq!(page.len(), *length, "another long page");
                page.into_bytes()
            }
        }
    }
}

/// The one long page of the old tests: a link that leads to another site, and sixty links to that site.
fn page_of_sixty_links() -> String {
    let link = |number| format!("<a href=\"https://victim.example/p{number}\">P{number}</a>");
    let links: String = (0..60).map(link).collect();
    let go = "<a href=\"https://hop.example/go\">Go</a>";
    format!("<html><head></head><body>{go}{links}</body></html>")
}

/// The web and what it was asked.
pub(crate) struct Web {
    names: HashMap<String, Name>,
    routes: HashMap<String, Route>,
    otherwise: Route,
    asked: Mutex<Vec<String>>,
}

impl Web {
    /// The web of the recorded cases.
    pub(crate) fn recorded() -> Arc<Self> {
        let file = include_str!("../../../../../tests/golden/public-tools/page-web.json");
        let WebFile {
            names,
            otherwise,
            routes,
        } = serde_json::from_str(file).expect("a web");
        Arc::new(Self {
            names,
            routes,
            otherwise,
            asked: Mutex::default(),
        })
    }

    /// A web of these addresses only.
    pub(crate) fn of(routes: HashMap<String, Route>) -> Arc<Self> {
        Arc::new(Self {
            names: HashMap::new(),
            routes,
            otherwise: missing(),
            asked: Mutex::default(),
        })
    }

    /// Runs a check on this web from the start of a clock.
    pub(crate) fn run<T>(self: &Arc<Self>, check: impl AsyncFnOnce(Checks) -> T) -> T {
        self.run_with(Arc::new(Waits::default()), check)
    }

    /// Runs a check on this web with a clock of its own.
    pub(crate) fn run_with<T>(
        self: &Arc<Self>,
        clock: Arc<dyn Clock>,
        check: impl AsyncFnOnce(Checks) -> T,
    ) -> T {
        let mut runtime = Builder::new_current_thread();
        let runtime = runtime.enable_time().start_paused(true);
        let runtime = runtime.build().expect("a runtime");
        runtime.block_on(async { check(Checks::new(self.clone(), clock)).await })
    }

    /// The requests since the last call, sorted, as the recorded cases write them.
    pub(crate) fn asked(&self) -> Vec<String> {
        let mut asked = std::mem::take(&mut *self.asked.lock().expect("a list"));
        asked.sort_unstable();
        asked
    }

    async fn look_up(&self, url: &Url) -> Result<(), OutboundError> {
        let addresses = match url.host() {
            Some(Host::Ipv4(address)) => vec![address.into()],
            Some(Host::Ipv6(address)) => vec![address.into()],
            Some(Host::Domain(name)) => match self.names.get(name) {
                None => return Ok(()),
                Some(Name::Addresses(addresses)) => addresses.clone(),
                Some(Name::Fails(how)) => return Err(no_address(how).await),
            },
            None => return Err(no_answer(Reason::RequestNotValid)),
        };
        if addresses.into_iter().any(is_private) {
            return Err(no_answer(Reason::AddressNotPublic));
        }
        Ok(())
    }
}

fn missing() -> Route {
    Route::Answers {
        status: 404,
        headers: Headers::Pairs(vec![("content-type".into(), "text/plain".into())]),
        body: Body::Text(String::new()),
        delay_ms: 0,
    }
}

fn is_private(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => {
            address.is_private() || address.is_loopback() || address.is_link_local()
        }
        IpAddr::V6(address) => address.is_loopback(),
    }
}

fn no_answer(reason: Reason) -> OutboundError {
    OutboundError::new(reason, "a made-up failure")
}

async fn no_address(how: &str) -> OutboundError {
    match how {
        "not found" => no_answer(Reason::NameNotFound),
        "no answer" => {
            sleep(LOOKUP_WAIT).await;
            no_answer(Reason::NameNotResolved)
        }
        _ => no_answer(Reason::NameNotResolved),
    }
}

fn no_connection(how: &str) -> OutboundError {
    no_answer(match how {
        "name not found" => Reason::NameNotFound,
        "connection refused" => Reason::ConnectionRefused,
        "connection reset" | "socket closed" => Reason::ConnectionClosed,
        "connect timeout" => Reason::ConnectionTimedOut,
        "headers timeout" => Reason::TimedOut,
        "certificate expired" => Reason::CertificateExpired,
        "certificate for another name" => Reason::CertificateForAnotherName,
        "certificate not verified" => Reason::CertificateNotVerified,
        "self-signed certificate" | "self-signed certificate in the chain" => {
            Reason::CertificateSelfSigned
        }
        _ => Reason::Other,
    })
}

/// A request as the recorded cases write it.
fn line(request: &HttpRequest) -> String {
    let accept = request.headers.iter().find(|(name, _)| name == "accept");
    let accept = accept.map_or("", |(_, accept)| accept);
    let line = format!("GET {} | accept: {accept}", request.url);
    match request.options.max_bytes {
        PAGE_BYTES => line,
        SITEMAP_BYTES => format!("{line} | at most {SITEMAP_BYTES} bytes"),
        _ => format!("{line} | status only"),
    }
}

/// Lets the requests that are under way go on first, in their order, as they do on a real network.
async fn take_turns() {
    let mut has_waited = false;
    poll_fn(|context| {
        if std::mem::replace(&mut has_waited, true) {
            return Poll::Ready(());
        }
        context.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}

#[async_trait]
impl Outbound for Web {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        self.asked.lock().expect("a list").push(line(&request));
        take_turns().await;
        self.look_up(&request.url).await?;
        let route = self.routes.get(request.url.as_str());
        match route.unwrap_or(&self.otherwise) {
            Route::Fails { failure } => Err(no_connection(failure)),
            Route::Answers {
                status,
                headers,
                body,
                delay_ms,
            } => {
                let delay = Duration::from_millis(*delay_ms);
                sleep(delay.min(ANSWER_TIMEOUT)).await;
                if delay >= ANSWER_TIMEOUT {
                    return Err(no_answer(Reason::TimedOut));
                }
                let headers = match headers {
                    Headers::ByName(headers) => headers.clone().into_iter().collect(),
                    Headers::Pairs(headers) => headers.clone(),
                };
                Ok(HttpStream {
                    status: *status,
                    url: request.url,
                    headers,
                    body: Box::new(Pieces(body.bytes())),
                })
            }
        }
    }

    async fn text_records(&self, _name: &str) -> Result<Vec<String>, OutboundError> {
        Err(no_answer(Reason::Other))
    }
}

struct Pieces(Vec<u8>);

#[async_trait]
impl BodyReader for Pieces {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        let rest = self.0.split_off(self.0.len().min(PIECE));
        let piece = std::mem::replace(&mut self.0, rest);
        Ok((!piece.is_empty()).then_some(piece))
    }
}

/// The time of the runtime, which stands still while something works.
#[derive(Default)]
struct Waits(OnceLock<Instant>);

#[async_trait]
impl Clock for Waits {
    fn now(&self) -> Duration {
        self.0.get_or_init(Instant::now).elapsed()
    }

    async fn sleep(&self, duration: Duration) {
        sleep(duration).await;
    }
}
