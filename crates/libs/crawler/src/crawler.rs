// SPDX-License-Identifier: Apache-2.0
//! One crawl of one site: the rules of its hosts, and the visit of one address with its redirects.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ever_pinler_audit_rule_api::{Answer, FoundBy, Hop, Outcome, Page, RobotsFile, Trouble};
use ever_pinler_plugin_api::outbound::{
    CallOptions, HttpRequest, HttpStream, Outbound, OutboundError, Reason, Redirects,
};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::address::{self, origin};
use crate::charset::decode;
use crate::document::{self, Source};
use crate::pace::{Clock, Pace, Speed};
use crate::robots::{self, Robots};
use crate::scope::Scope;

/// How a crawl behaves toward a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manners {
    /// What the crawl calls itself in every request.
    pub agent: String,
    /// The name rules for crawlers know it by.
    pub robots_name: String,
    /// The longest wait for one answer, in milliseconds.
    pub timeout_ms: u32,
    /// The most bytes of a page that are read. A longer page is read up to here.
    pub most_bytes: u64,
    /// The most redirects of one address that are followed.
    pub most_redirects: u8,
    /// How often an address is asked again when its host says it is busy.
    pub patience: u8,
    /// Headers sent along to the site only, for example to sign in to a site that is not public yet. Never written to
    /// a log.
    #[serde(skip)]
    pub headers: Vec<(String, String)>,
}

impl Manners {
    /// The usual manners, under this name.
    #[must_use]
    pub fn named(agent: &str, robots_name: &str) -> Self {
        Self {
            agent: agent.to_owned(),
            robots_name: robots_name.to_owned(),
            timeout_ms: 20_000,
            most_bytes: 5 * 1024 * 1024,
            most_redirects: 5,
            patience: 2,
            headers: Vec::new(),
        }
    }
}

/// What the rules of one host say, and what the host answered for them.
#[derive(Debug, Clone)]
pub struct HostRules {
    /// The rules.
    pub robots: Arc<Robots>,
    /// The file as a fact of the site.
    pub file: RobotsFile,
    /// Why the host gave no answer for its rules. A crawl reads nothing of such a host.
    pub trouble: Option<Trouble>,
}

/// The text of a page as it came, for a reader that looks for other things than the facts of [`Page`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageSource {
    /// The page, in the character set it names.
    pub text: String,
    /// Whether it is HTML, and not plain text.
    pub is_html: bool,
}

/// The kinds of pages a visit reads. It opens no other: of a file of another kind not one byte is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Takes {
    Html,
    HtmlAndPlainText,
}

/// The body of a page that is read, with what its answer said of it.
struct Body {
    headers: Vec<(String, String)>,
    bytes: Vec<u8>,
    is_html: bool,
}

/// One crawl of one site.
pub struct Crawler {
    outbound: Arc<dyn Outbound>,
    scope: Scope,
    manners: Manners,
    pace: Pace,
    rules: Mutex<HashMap<String, HostRules>>,
}

/// The longest body of a file of rules for crawlers that is read.
const ROBOTS_BYTES: u64 = robots::MOST_BYTES as u64;
/// The longest wait a host may ask for before it is asked again.
const LONGEST_RETRY: Duration = Duration::from_secs(60);

impl Crawler {
    /// A crawl of the pages of `scope`, which asks through `outbound` alone.
    #[must_use]
    pub fn new(
        outbound: Arc<dyn Outbound>,
        clock: Arc<dyn Clock>,
        scope: Scope,
        manners: Manners,
        speed: Speed,
    ) -> Self {
        Self {
            outbound,
            scope,
            manners,
            pace: Pace::new(clock, speed),
            rules: Mutex::new(HashMap::new()),
        }
    }

    /// What may be read.
    #[must_use]
    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    /// How the crawl behaves.
    #[must_use]
    pub fn manners(&self) -> &Manners {
        &self.manners
    }

    /// The pace of its hosts.
    #[must_use]
    pub fn pace(&self) -> &Pace {
        &self.pace
    }

    pub(crate) fn outbound(&self) -> &Arc<dyn Outbound> {
        &self.outbound
    }

    pub(crate) fn clock(&self) -> &Arc<dyn Clock> {
        self.pace.clock()
    }

    fn options(&self, max_bytes: u64) -> CallOptions {
        CallOptions {
            timeout_ms: self.manners.timeout_ms.into(),
            max_bytes,
            redirects: Redirects::Return,
            web_ports_only: true,
            allowed_hosts: Some(self.scope.allowed_hosts()),
            ..CallOptions::default()
        }
    }

    pub(crate) fn request(&self, url: Url, accept: &str, max_bytes: u64) -> HttpRequest {
        let mut request = HttpRequest::get(url)
            .header("user-agent", self.manners.agent.as_str())
            .header("accept", accept)
            .options(self.options(max_bytes));
        for (name, value) in &self.manners.headers {
            request = request.header(name, value.as_str());
        }
        request
    }

    /// The rules of the host of an address, read once per crawl.
    pub async fn rules(&self, url: &Url) -> HostRules {
        let origin = origin(url);
        if let Some(known) = self.known_rules(&origin) {
            return known;
        }
        let read = self.read_rules(url).await;
        if let Some(pause) = read.robots.delay_ms(&self.manners.robots_name) {
            self.pace.ask_pause(&origin, Duration::from_millis(pause));
        }
        let mut rules = self.rules.lock().unwrap_or_else(PoisonError::into_inner);
        rules.entry(origin).or_insert(read).clone()
    }

    fn known_rules(&self, origin: &str) -> Option<HostRules> {
        let rules = self.rules.lock().unwrap_or_else(PoisonError::into_inner);
        rules.get(origin).cloned()
    }

    /// The file of rules, after up to five redirects on the same site. A file behind more, or on another site, is one
    /// that is not there.
    async fn read_rules(&self, url: &Url) -> HostRules {
        let mut address = url.clone();
        address.set_path("/robots.txt");
        address.set_query(None);
        let first = address.clone();
        let mut answer = None;
        let mut trouble = None;
        for _ in 0..=self.manners.most_redirects {
            let _turn = self.pace.turn(&origin(&address)).await;
            let request = self.request(address.clone(), "text/plain,*/*;q=0.5", ROBOTS_BYTES * 2);
            let stream = match self.outbound.open(request).await {
                Ok(stream) => stream,
                Err(error) => {
                    trouble = Some(self::trouble(error.reason));
                    break;
                }
            };
            let next = stream
                .header("location")
                .and_then(|to| address::read(to, &address));
            let leads_on = (300..400).contains(&stream.status) && next.is_some();
            if !leads_on {
                answer = Some((stream.status, read_up_to(stream, ROBOTS_BYTES).await.0));
                break;
            }
            let Some(next) = next.filter(|next| self.scope.is_on_site(next)) else {
                answer = Some((404, Vec::new()));
                break;
            };
            address = next;
        }
        let robots = match &answer {
            Some((status, body)) => Robots::of_answer(*status, body),
            None => Robots::closed(),
        };
        let file = RobotsFile {
            address: first,
            status: answer.as_ref().map(|(status, _)| *status),
            is_closed: robots.is_closed(),
            sitemaps: robots.sitemaps().to_vec(),
            names_crawler: robots.names(&self.manners.robots_name),
        };
        HostRules {
            robots: Arc::new(robots),
            file,
            trouble,
        }
    }

    /// Reads one address and follows its redirects on the site. Every step asks the rules of its host first.
    ///
    /// `claim` is asked before a redirect is followed: an address it refuses is one the crawl reads by itself, so the
    /// page ends there as [`Outcome::Redirected`].
    pub async fn visit(
        &self,
        asked: Url,
        found_by: FoundBy,
        depth: Option<u16>,
        claim: &(dyn Fn(&Url) -> bool + Sync),
    ) -> Page {
        let mut page = Page::unanswered(asked, found_by, depth);
        let Some(body) = self.arrive(&mut page, Takes::Html, claim).await else {
            return page;
        };
        let source = Source {
            address: &page.address,
            headers: &body.headers,
            body: &body.bytes,
        };
        let is_inside = |url: &Url| self.scope.leaves_out(url).is_none();
        page.document = Some(document::read(source, &is_inside));
        page
    }

    /// Reads one address as [`Crawler::visit`] does, with the same rules and the same pace, and gives the text of the
    /// page and not its facts. Plain text is read too. None: how the visit ended says why.
    pub async fn source(&self, asked: Url) -> (Page, Option<PageSource>) {
        let mut page = Page::unanswered(asked, FoundBy::Start, None);
        let follows_all = |_: &Url| true;
        let body = self
            .arrive(&mut page, Takes::HtmlAndPlainText, &follows_all)
            .await;
        let source = body.map(|body| {
            let content_type = body.headers.iter().find(|(name, _)| name == "content-type");
            let content_type = content_type.map(|(_, value)| value.as_str());
            PageSource {
                text: decode(&body.bytes, content_type).text.into_owned(),
                is_html: body.is_html,
            }
        });
        (page, source)
    }

    /// Goes to the address of a page, over its redirects, and gives the body of a page of a kind that is taken.
    async fn arrive(
        &self,
        page: &mut Page,
        takes: Takes,
        claim: &(dyn Fn(&Url) -> bool + Sync),
    ) -> Option<Body> {
        let mut address = page.asked.clone();
        loop {
            if self.scope.leaves_out(&address).is_some() {
                page.outcome = Outcome::LeadsAway;
                page.leads_to = Some(address.to_string());
                return None;
            }
            let rules = self.rules(&address).await;
            if let Some(trouble) = rules.trouble {
                page.address = address;
                page.trouble = Some(trouble);
                return None;
            }
            let verdict = rules.robots.verdict(&self.manners.robots_name, &address);
            if !verdict.is_allowed {
                page.address = address;
                page.outcome = Outcome::RobotsRefused;
                return None;
            }
            let next = match self.step(page, address, takes).await {
                Step::Next(next) => next,
                Step::Ended(body) => return body,
            };
            if self.scope.leaves_out(&next).is_none() && !claim(&next) {
                page.outcome = Outcome::Redirected;
                page.leads_to = Some(next.to_string());
                return None;
            }
            address = next;
        }
    }

    /// Asks one address.
    async fn step(&self, page: &mut Page, address: Url, takes: Takes) -> Step {
        let (stream, first_byte_ms, started) = self.ask(&address).await;
        let stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                page.address = address;
                page.trouble = Some(trouble(error.reason));
                return Step::Ended(None);
            }
        };
        page.address = address.clone();
        let location = stream.header("location").map(str::to_owned);
        if let Some(location) = location.filter(|_| (300..400).contains(&stream.status)) {
            let next = self.redirect(page, address, stream.status, &location);
            return next.map_or(Step::Ended(None), Step::Next);
        }
        let asked = Asked {
            first_byte_ms,
            started,
        };
        Step::Ended(self.answer(page, stream, asked, takes).await)
    }

    /// Asks with patience: a host that says it is busy is asked again after the wait it names.
    async fn ask(&self, address: &Url) -> (Result<HttpStream, OutboundError>, u32, Duration) {
        let origin = origin(address);
        let html = "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5";
        let max_bytes = self.manners.most_bytes.saturating_mul(2);
        let mut tries = 0;
        loop {
            let turn = self.pace.turn(&origin).await;
            let started = self.clock().now();
            let request = self.request(address.clone(), html, max_bytes);
            let opened = self.outbound.open(request).await;
            let first_byte_ms = millis(self.clock().now().saturating_sub(started));
            drop(turn);
            let busy = opened.as_ref().ok().and_then(busy_for);
            match busy {
                Some(wait) if tries < self.manners.patience => {
                    tries += 1;
                    self.pace.slow_down(&origin, wait);
                }
                _ => return (opened, first_byte_ms, started),
            }
        }
    }

    fn redirect(&self, page: &mut Page, from: Url, status: u16, location: &str) -> Option<Url> {
        let Some(next) = address::read(location, &from) else {
            page.outcome = Outcome::BrokenRedirect;
            page.leads_to = Some(location.to_owned());
            return None;
        };
        let comes_back = next == page.asked || page.redirects.iter().any(|hop| hop.address == next);
        page.redirects.push(Hop {
            address: from,
            status,
        });
        page.leads_to = Some(next.to_string());
        if comes_back {
            page.outcome = Outcome::RedirectLoop;
            return None;
        }
        if page.redirects.len() > usize::from(self.manners.most_redirects) {
            page.outcome = Outcome::TooManyRedirects;
            return None;
        }
        Some(next)
    }

    /// Writes down what a page answered, and gives its body when it is of a kind that is taken.
    async fn answer(
        &self,
        page: &mut Page,
        stream: HttpStream,
        asked: Asked,
        takes: Takes,
    ) -> Option<Body> {
        let status = stream.status;
        let content_type = stream.header("content-type").map(str::to_owned);
        let kind = content_type.as_deref().map(media_type);
        let is_success = (200..300).contains(&status);
        let is_html = kind
            .as_deref()
            .is_none_or(|kind| kind == "text/html" || kind == "application/xhtml+xml");
        let is_plain = takes == Takes::HtmlAndPlainText && kind.as_deref() == Some("text/plain");
        let headers = stream.headers.clone();
        let declared = stream
            .header("content-length")
            .and_then(|value| value.trim().parse().ok());
        let (body, is_cut) = if is_success && (is_html || is_plain) {
            read_up_to(stream, self.manners.most_bytes).await
        } else {
            (Vec::new(), false)
        };
        let reads_html = is_html && (kind.is_some() || body.trim_ascii_start().starts_with(b"<"));
        page.answer = Some(Answer {
            status,
            content_type: kind,
            bytes: if body.is_empty() {
                declared.unwrap_or(0)
            } else {
                u64::try_from(body.len()).unwrap_or(u64::MAX)
            },
            is_cut,
            first_byte_ms: asked.first_byte_ms,
            whole_ms: millis(self.clock().now().saturating_sub(asked.started)),
        });
        page.outcome = match (is_success, reads_html || is_plain) {
            (false, _) => Outcome::Refused,
            (true, false) => Outcome::NotHtml,
            (true, true) => Outcome::Read,
        };
        (page.outcome == Outcome::Read).then_some(Body {
            headers,
            bytes: body,
            is_html: reads_html,
        })
    }
}

/// When an address was asked, and how long its answer took to begin.
struct Asked {
    first_byte_ms: u32,
    started: Duration,
}

/// What asking one address leads to.
enum Step {
    /// The next address of a redirect that is worth following.
    Next(Url),
    /// The visit is over, with the body of a page that is read.
    Ended(Option<Body>),
}

/// The body up to so many bytes, and whether there was more. A body that breaks off counts up to where it broke.
pub(crate) async fn read_up_to(mut stream: HttpStream, most: u64) -> (Vec<u8>, bool) {
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let mut body = Vec::new();
    loop {
        match stream.body.next().await {
            Ok(Some(piece)) => {
                let room = most - body.len();
                if piece.len() > room {
                    body.extend_from_slice(&piece[..room]);
                    return (body, true);
                }
                body.extend_from_slice(&piece);
            }
            Ok(None) => return (body, false),
            Err(error) => return (body, error.reason == Reason::TooLarge),
        }
    }
}

/// How long a host asks to wait, when it says it is busy.
fn busy_for(stream: &HttpStream) -> Option<Duration> {
    if !matches!(stream.status, 429 | 503) {
        return None;
    }
    let named = stream
        .header("retry-after")
        .and_then(|value| value.trim().parse::<u64>().ok());
    let wait = named.map_or(Duration::from_secs(10), Duration::from_secs);
    Some(wait.min(LONGEST_RETRY))
}

fn media_type(content_type: &str) -> String {
    let kind = content_type.split(';').next().unwrap_or_default();
    kind.trim().to_ascii_lowercase()
}

fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

/// What a page records about a call without an answer.
pub(crate) fn trouble(reason: Reason) -> Trouble {
    match reason {
        Reason::NameNotFound => Trouble::NameNotFound,
        Reason::NameNotResolved
        | Reason::ConnectionRefused
        | Reason::ConnectionTimedOut
        | Reason::NoPlace
        | Reason::ConnectionClosed => Trouble::NotReached,
        Reason::TimedOut => Trouble::TooSlow,
        Reason::CertificateExpired
        | Reason::CertificateForAnotherName
        | Reason::CertificateNotVerified
        | Reason::CertificateSelfSigned => Trouble::Certificate,
        Reason::AddressNotPublic
        | Reason::PortNotAllowed
        | Reason::SchemeNotAllowed
        | Reason::HostNotGranted
        | Reason::RequestNotValid => Trouble::NotAllowed,
        Reason::TooLarge | Reason::RedirectRefused | Reason::TooManyRedirects | Reason::Other => {
            Trouble::Other
        }
    }
}
