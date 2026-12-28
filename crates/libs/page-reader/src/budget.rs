// SPDX-License-Identifier: Apache-2.0
//! The seconds, requests and bytes of one piece of work, and the one way it sends a request.

use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ever_pinler_crawler::Clock;
use ever_pinler_plugin_api::outbound::{
    CallOptions, HttpRequest, LookupGate, Outbound, OutboundError, Reason, Redirects,
};
use futures_util::future::{Either, select};
use url::Url;

use crate::address::check_scope;
use crate::html::Tree;
use crate::{Failure, USER_AGENT};

/// How long one request may take.
const REQUEST_MS: u64 = 12_000;

const OUT_OF_TIME: &str = "The crawl duration limit was reached.";
const OUT_OF_REQUESTS: &str = "The HTTP request limit was reached.";
const OUT_OF_BYTES: &str = "The total transfer limit was reached.";

/// The guarded client and the clock of whoever reads.
#[derive(Clone)]
pub struct Reader {
    outbound: Arc<dyn Outbound>,
    clock: Arc<dyn Clock>,
    lookups: Option<LookupGate>,
}

impl Reader {
    /// A reader that sends its requests through this client.
    #[must_use]
    pub fn new(outbound: Arc<dyn Outbound>, clock: Arc<dyn Clock>) -> Self {
        Self {
            outbound,
            clock,
            lookups: None,
        }
    }

    /// Looks up its names in a queue of its own, so a name server that never answers holds up no other work.
    #[must_use]
    pub fn lookups(mut self, gate: LookupGate) -> Self {
        self.lookups = Some(gate);
        self
    }
}

/// The most one piece of work may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// How long it may take.
    pub time: Duration,
    /// How many requests it may send, those of redirects and robots files included.
    pub requests: u32,
    /// How many bytes all answers together may have.
    pub bytes: u64,
}

/// What a piece of work used so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    /// How long it took.
    pub time: Duration,
    /// The requests it sent.
    pub requests: u32,
    /// The bytes of all answers together.
    pub bytes: u64,
}

/// What a request is for.
#[derive(Debug, Clone, Copy)]
pub struct Wanted {
    /// The kinds of answers the site is asked for.
    pub accept: &'static str,
    /// None: only the status is wanted, and the body is thrown away unread.
    pub body: Option<Longest>,
}

/// The longest body that is read, and what a longer one is told.
#[derive(Debug, Clone, Copy)]
pub struct Longest {
    /// Its most bytes.
    pub bytes: usize,
    /// Why a longer one is not read.
    pub sentence: &'static str,
}

impl Longest {
    /// A page or a robots file.
    pub const PAGE: Self = Self {
        bytes: 2_000_000,
        sentence: "Page exceeds the 2 MB collection limit.",
    };
}

/// An answer, whatever its status.
#[derive(Debug, Clone)]
pub struct Answer {
    /// The address that answered.
    pub url: Url,
    /// Its status.
    pub status: u16,
    headers: Vec<(String, String)>,
    /// What it sent. Empty when only the status was wanted.
    pub body: Vec<u8>,
}

impl Answer {
    /// The values of a header, those of one that came several times with commas between.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<String> {
        let same = self.headers.iter().filter(|(header, _)| header == name);
        let values: Vec<&str> = same.map(|(_, value)| value.as_str()).collect();
        (!values.is_empty()).then(|| values.join(", "))
    }

    /// Where the answer leads to.
    #[must_use]
    pub fn location(&self) -> Option<String> {
        self.header("location").filter(|place| !place.is_empty())
    }

    /// Whether it has what was asked for.
    #[must_use]
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Whether it only leads somewhere else.
    #[must_use]
    pub fn is_redirect(&self) -> bool {
        (300..400).contains(&self.status)
    }

    /// The body as UTF-8. Bytes that are no text are replaced.
    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Whether its header says that it is an HTML page.
    #[must_use]
    pub fn is_html(&self) -> bool {
        let kind = self.header("content-type").unwrap_or_default();
        let kind = kind.to_ascii_lowercase();
        kind.contains("text/html") || kind.contains("application/xhtml+xml")
    }
}

/// What a piece of work has left. The first limit it reaches ends it: from then on every request is answered with that
/// limit and none is sent.
pub struct Budget<'a> {
    reader: &'a Reader,
    limits: Limits,
    began: Duration,
    used: Mutex<Used>,
}

#[derive(Debug, Default)]
struct Used {
    requests: u32,
    bytes: u64,
    /// The limit that ended the work. Nothing is asked after it.
    ended: Option<&'static str>,
}

impl Used {
    fn end(&mut self, limit: &'static str) -> Failure {
        Failure::Limit(self.ended.get_or_insert(limit))
    }
}

impl<'a> Budget<'a> {
    /// The whole budget of a piece of work that begins now.
    #[must_use]
    pub fn new(reader: &'a Reader, limits: Limits) -> Self {
        Self {
            reader,
            limits,
            began: reader.clock.now(),
            used: Mutex::default(),
        }
    }

    /// The time of the caller.
    #[must_use]
    pub fn now(&self) -> Duration {
        self.reader.clock.now()
    }

    /// What was used so far.
    #[must_use]
    pub fn usage(&self) -> Usage {
        let used = self.used();
        Usage {
            time: self.now().saturating_sub(self.began),
            requests: used.requests,
            bytes: used.bytes,
        }
    }

    /// Asks an address of a site and reads what is wanted of the answer. A redirect is an answer like any other. The
    /// robots file is not asked: that is what a [`Site`](crate::Site) is for.
    ///
    /// # Errors
    ///
    /// No answer came, or a limit was reached.
    pub async fn ask(&self, url: &Url, site: &str, wanted: Wanted) -> Result<Answer, Failure> {
        self.begin()?;
        check_scope(url, site)?;
        let answer = self.before_the_end(self.exchange(url, wanted)).await??;
        self.check_time()?;
        Ok(answer)
    }

    /// Waits as the site asks for, but not past the end of the work.
    ///
    /// # Errors
    ///
    /// The time is over.
    pub async fn wait(&self, how_long: Duration) -> Result<(), Failure> {
        self.before_the_end(self.reader.clock.sleep(how_long)).await
    }

    /// Ends the work at a limit of the caller. The answer names the first limit that was reached.
    pub fn end(&self, limit: &'static str) -> Failure {
        self.used().end(limit)
    }

    /// Reads a page into its tree. One that takes too long to read, or whose tree grows too large, ends the work as one
    /// that took too long.
    ///
    /// # Errors
    ///
    /// The page cannot be read into its tree.
    pub fn tree(&self, page: &str) -> Result<Tree, Failure> {
        Tree::read(page, &*self.reader.clock).ok_or_else(|| self.end(OUT_OF_TIME))
    }

    fn ends_at(&self) -> Duration {
        self.began + self.limits.time
    }

    /// Waits for this, but not past the end of the work.
    ///
    /// # Errors
    ///
    /// The time is over.
    pub async fn before_the_end<T>(&self, work: impl Future<Output = T>) -> Result<T, Failure> {
        let left = self.ends_at().saturating_sub(self.now());
        let end = self.reader.clock.sleep(left);
        match select(pin!(work), pin!(end)).await {
            Either::Left((done, _)) => Ok(done),
            Either::Right(_) => Err(self.end(OUT_OF_TIME)),
        }
    }

    fn begin(&self) -> Result<(), Failure> {
        self.check_time()?;
        let mut used = self.used();
        if used.bytes >= self.limits.bytes {
            return Err(used.end(OUT_OF_BYTES));
        }
        if used.requests >= self.limits.requests {
            return Err(used.end(OUT_OF_REQUESTS));
        }
        used.requests += 1;
        Ok(())
    }

    /// Whether the work may go on.
    ///
    /// # Errors
    ///
    /// A limit was reached before, or the time is over.
    pub fn check_time(&self) -> Result<(), Failure> {
        let mut used = self.used();
        if let Some(limit) = used.ended {
            return Err(Failure::Limit(limit));
        }
        if self.now() >= self.ends_at() {
            return Err(used.end(OUT_OF_TIME));
        }
        Ok(())
    }

    fn charge(&self, bytes: usize) -> Result<(), Failure> {
        let mut used = self.used();
        used.bytes += u64::try_from(bytes).unwrap_or(u64::MAX);
        if used.bytes > self.limits.bytes {
            return Err(used.end(OUT_OF_BYTES));
        }
        Ok(())
    }

    async fn exchange(&self, url: &Url, wanted: Wanted) -> Result<Answer, Failure> {
        let request = self.request(url, wanted);
        let opened = self.reader.outbound.open(request).await;
        let mut stream = opened.map_err(|error| failure(&error, wanted))?;
        let mut body = Vec::new();
        if let Some(longest) = wanted.body {
            while let Some(piece) = stream
                .body
                .next()
                .await
                .map_err(|error| failure(&error, wanted))?
            {
                self.charge(piece.len())?;
                body.extend_from_slice(&piece);
                if body.len() > longest.bytes {
                    return Err(Failure::said(longest.sentence));
                }
            }
        }
        Ok(Answer {
            url: url.clone(),
            status: stream.status,
            headers: stream.headers,
            body,
        })
    }

    fn request(&self, url: &Url, wanted: Wanted) -> HttpRequest {
        // The client reads no byte of a body nobody asks for, so its length does not matter then.
        let longest = wanted.body.map(|longest| longest.bytes);
        let longest = longest.and_then(|bytes| u64::try_from(bytes).ok());
        let options = CallOptions {
            timeout_ms: REQUEST_MS,
            max_bytes: longest.unwrap_or(u64::MAX),
            redirects: Redirects::Return,
            web_ports_only: true,
            lookup_gate: self.reader.lookups.clone(),
            ..CallOptions::default()
        };
        HttpRequest::get(url.clone())
            .header("user-agent", USER_AGENT)
            .header("accept", wanted.accept)
            .options(options)
    }

    /// No step leaves the numbers half written, so they are good after a panic too.
    fn used(&self) -> MutexGuard<'_, Used> {
        self.used.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn failure(error: &OutboundError, wanted: Wanted) -> Failure {
    match (error.reason, wanted.body) {
        (Reason::TooLarge, Some(longest)) => Failure::said(longest.sentence),
        (reason, _) => Failure::NoAnswer(reason),
    }
}
