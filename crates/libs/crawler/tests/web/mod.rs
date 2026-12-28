// SPDX-License-Identifier: Apache-2.0
//! A made-up web, served by the test itself: sites of thousands of pages, loops, traps, hosts that are slow, broken or
//! that answer with pages without end. Time is made up too, so a crawl at one page a second takes no real time.

#![allow(
    dead_code,
    reason = "each test file uses its own part of the made-up web"
)]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use ever_pinler_crawler::{Clock, Crawler, Manners, Speed, scope::Scope};
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use url::Url;

/// Time that passes only when somebody waits.
#[derive(Default)]
pub(crate) struct MadeUpClock {
    micros: AtomicU64,
}

#[async_trait]
impl Clock for MadeUpClock {
    fn now(&self) -> Duration {
        Duration::from_micros(self.micros.load(Ordering::SeqCst))
    }

    async fn sleep(&self, how_long: Duration) {
        let micros = u64::try_from(how_long.as_micros()).unwrap_or(u64::MAX);
        self.micros.fetch_add(micros, Ordering::SeqCst);
        tokio::task::yield_now().await;
    }
}

/// What a made-up host answers.
pub(crate) enum Reply {
    /// A page.
    Page {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// A page whose body never ends.
    Endless,
    /// No answer.
    Fails(Reason),
    /// The answer comes after so long.
    Slow(Duration, Box<Reply>),
}

impl Reply {
    pub(crate) fn html(body: impl Into<String>) -> Self {
        Self::with_type(200, "text/html; charset=utf-8", body.into().into_bytes())
    }

    pub(crate) fn with_type(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self::Page {
            status,
            headers: vec![("content-type".to_owned(), content_type.to_owned())],
            body,
        }
    }

    pub(crate) fn status(status: u16) -> Self {
        Self::with_type(status, "text/html", Vec::new())
    }

    pub(crate) fn redirect(status: u16, to: &str) -> Self {
        Self::Page {
            status,
            headers: vec![("location".to_owned(), to.to_owned())],
            body: Vec::new(),
        }
    }

    pub(crate) fn header(mut self, name: &str, value: &str) -> Self {
        if let Self::Page { headers, .. } = &mut self {
            headers.push((name.to_owned(), value.to_owned()));
        }
        self
    }
}

type Site = Box<dyn Fn(&Url) -> Reply + Send + Sync>;

/// One request the web saw.
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    pub(crate) url: Url,
    pub(crate) agent: String,
    pub(crate) at: Duration,
}

/// The made-up web.
pub(crate) struct Web {
    clock: Arc<MadeUpClock>,
    sites: HashMap<String, Site>,
    seen: Mutex<Vec<Seen>>,
    running: Mutex<HashMap<String, u32>>,
    most_running: Mutex<HashMap<String, u32>>,
}

impl Web {
    pub(crate) fn new(clock: Arc<MadeUpClock>) -> Self {
        Self {
            clock,
            sites: HashMap::new(),
            seen: Mutex::new(Vec::new()),
            running: Mutex::new(HashMap::new()),
            most_running: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn site(
        mut self,
        host: &str,
        answer: impl Fn(&Url) -> Reply + Send + Sync + 'static,
    ) -> Self {
        self.sites.insert(host.to_owned(), Box::new(answer));
        self
    }

    pub(crate) fn seen(&self) -> Vec<Seen> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn asked(&self, address: &str) -> usize {
        let seen = self.seen();
        seen.iter()
            .filter(|one| one.url.as_str() == address)
            .count()
    }

    pub(crate) fn most_at_once(&self, host: &str) -> u32 {
        let most = self
            .most_running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        most.get(host).copied().unwrap_or(0)
    }

    fn enter(&self, host: &str) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let now = running.entry(host.to_owned()).or_insert(0);
        *now += 1;
        let mut most = self
            .most_running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let most = most.entry(host.to_owned()).or_insert(0);
        *most = (*most).max(*now);
    }

    fn leave(&self, host: &str) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(now) = running.get_mut(host) {
            *now -= 1;
        }
    }
}

struct Pieces {
    left: Vec<u8>,
    endless: bool,
    sent: u64,
    max_bytes: u64,
}

const PIECE: usize = 16 * 1024;

#[async_trait]
impl BodyReader for Pieces {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        if self.sent >= self.max_bytes {
            return Err(OutboundError::new(Reason::TooLarge, "too large"));
        }
        if self.endless {
            self.sent += PIECE as u64;
            return Ok(Some(b"<p>more words ".repeat(PIECE / 14)));
        }
        if self.left.is_empty() {
            return Ok(None);
        }
        let size = self.left.len().min(PIECE);
        let piece: Vec<u8> = self.left.drain(..size).collect();
        self.sent += piece.len() as u64;
        Ok(Some(piece))
    }
}

#[async_trait]
impl Outbound for Web {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let url = request.url.clone();
        let host = url.host_str().unwrap_or_default().to_owned();
        let granted = request
            .options
            .allowed_hosts
            .as_ref()
            .is_none_or(|hosts| hosts.iter().any(|allowed| allowed.covers(&host)));
        if !granted {
            return Err(OutboundError::new(Reason::HostNotGranted, "not granted"));
        }
        let agent = request
            .headers
            .iter()
            .find(|(name, _)| name == "user-agent")
            .map_or_else(String::new, |(_, value)| value.clone());
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Seen {
                url: url.clone(),
                agent,
                at: self.clock.now(),
            });
        let Some(site) = self.sites.get(&host) else {
            return Err(OutboundError::new(Reason::NameNotFound, "no such name"));
        };
        self.enter(&host);
        let mut reply = site(&url);
        let timeout = Duration::from_millis(request.options.timeout_ms);
        if let Reply::Slow(wait, later) = reply {
            if wait > timeout {
                self.clock.sleep(timeout).await;
                self.leave(&host);
                return Err(OutboundError::new(Reason::TimedOut, "too slow"));
            }
            self.clock.sleep(wait).await;
            reply = *later;
        } else {
            self.clock.sleep(Duration::from_millis(5)).await;
        }
        self.leave(&host);
        let max_bytes = request.options.max_bytes;
        let (status, headers, body) = match reply {
            Reply::Page {
                status,
                headers,
                body,
            } => (
                status,
                headers,
                Pieces {
                    left: body,
                    endless: false,
                    sent: 0,
                    max_bytes,
                },
            ),
            Reply::Endless => (
                200,
                vec![("content-type".to_owned(), "text/html".to_owned())],
                Pieces {
                    left: Vec::new(),
                    endless: true,
                    sent: 0,
                    max_bytes,
                },
            ),
            Reply::Fails(reason) => return Err(OutboundError::new(reason, "made-up failure")),
            Reply::Slow(..) => return Err(OutboundError::new(Reason::Other, "slow twice")),
        };
        Ok(HttpStream {
            status,
            url,
            headers,
            body: Box::new(body),
        })
    }

    async fn text_records(&self, _name: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

/// The name this crawler goes by in the tests.
pub(crate) const AGENT: &str = "EverPinler/0.1 (+https://pinler.com/crawler)";

/// A crawler of `host` through this web.
pub(crate) fn crawler(
    web: &Arc<Web>,
    clock: &Arc<MadeUpClock>,
    scope: Scope,
    speed: Speed,
) -> Crawler {
    let mut manners = Manners::named(AGENT, "EverPinler");
    manners.most_bytes = 256 * 1024;
    Crawler::new(web.clone(), clock.clone(), scope, manners, speed)
}

/// As fast as the tests want: eight at once, no pause.
/// The time of a round in the tests: long enough for every round of the made-up web.
pub(crate) const ROUND_TIME: Duration = Duration::from_secs(3_600);

pub(crate) const FAST: Speed = Speed {
    parallel: 8,
    pause_ms: 0,
};

#[expect(clippy::panic, reason = "a test stops on an address it wrote wrong")]
pub(crate) fn url(text: &str) -> Url {
    Url::parse(text).unwrap_or_else(|_| panic!("{text} is an address"))
}

/// A shop of `pages` pages: each page `/p/{n}` links to ten others below it, to the start and to the next page.
pub(crate) fn shop_page(number: u32, pages: u32, filler: usize) -> String {
    let mut html = format!(
        "<!doctype html><html lang=en><head><title>Product {number}</title>\
         <meta name=description content=\"All about product {number}.\">\
         <link rel=canonical href=\"/p/{number}\"></head><body>\
         <nav><a href=\"/\">Home</a> <a href=\"/p/{next}\">Next</a></nav><main><h1>Product {number}</h1>",
        next = (number + 1) % pages,
    );
    for child in 1..=10 {
        let linked = number * 10 + child;
        if linked < pages {
            let _ = write!(html, "<a href=\"/p/{linked}\">Product {linked}</a> ");
        }
    }
    html.push_str(&"<p>Words that fill the page for the test. ".repeat(filler));
    html.push_str("</main></body></html>");
    html
}

/// The number of a page of the shop.
pub(crate) fn shop_number(url: &Url) -> Option<u32> {
    url.path().strip_prefix("/p/")?.parse().ok()
}
