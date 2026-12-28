// SPDX-License-Identifier: Apache-2.0
//! Checks of one page or one site that somebody names, for the free tools.
//!
//! Anyone can name any address here, so every request goes through the guarded client ([`Outbound`]), a check ends after
//! so many seconds, requests and bytes, and the names of its hosts are looked up in a queue of its own. Pages are read by
//! `page-reader`, only where the robots file of their site allows the crawler of Pinler to; a single link is asked for its
//! status without asking the robots file first.
//!
//! What a check finds are facts and [`Finding`]s. A check that could not begin says why in a sentence for the person who
//! asked: [`Refused`].
//!
//! [`Outbound`]: ever_pinler_plugin_api::outbound::Outbound

mod canonical;
mod limits;
mod links;
mod outline;
mod page;
mod refused;
mod robots;
mod sitemaps;
mod target;

use std::sync::Arc;

use ever_pinler_crawler::Clock;
use ever_pinler_page_reader::Reader;
use ever_pinler_plugin_api::outbound::{LookupGate, Outbound};
use serde::Serialize;

pub use ever_pinler_page_reader::{LONGEST_CRAWL_DELAY_SECONDS, ROBOTS_TOKEN, USER_AGENT, Waits};

pub use canonical::{CanonicalReport, Declaration, DeclaredIn, Hop};
pub use links::{Breadth, BrokenLinks, CheckedLink, LinkLimits, Outcome, PageRead, Summary};
pub use outline::{Heading, Outline, PageOutline};
pub use refused::Refused;
pub use robots::RobotsFile;
pub use sitemaps::{SitemapRead, SitemapSource, SitemapUrls};
pub use target::target;

/// The queue of name lookups all these checks share, so a name server that never answers holds up no other work.
const LOOKUPS: &str = "public-tools";
const LOOKUPS_AT_ONCE: u16 = 2;
const LOOKUP_WAIT_MS: u64 = 10_000;

/// How much one check reads.
pub mod most {
    /// Headings of a page.
    pub const HEADINGS: usize = 500;
    /// Links of a page.
    pub const LINKS_OF_A_PAGE: usize = 150;
    /// Links of a site.
    pub const LINKS_OF_A_SITE: usize = 200;
    /// Pages of a site.
    pub const PAGES: usize = 10;
    /// Addresses of sitemaps.
    pub const SITEMAP_URLS: usize = 5_000;
}

/// How much a finding matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// It has to be mended.
    Error,
    /// It may do harm.
    Warning,
    /// All is well.
    Ok,
}

/// Something a check found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// How much it matters.
    pub severity: Severity,
    /// What it is, for programs.
    pub code: &'static str,
    /// What it is, for people.
    pub message: String,
}

impl Finding {
    fn error(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, message)
    }

    fn warning(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, message)
    }

    fn ok(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Ok, code, message)
    }

    fn new(severity: Severity, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            severity,
            code,
            message: message.into(),
        }
    }
}

/// The checks, over the guarded client and the clock of whoever runs them.
#[derive(Clone)]
pub struct Checks {
    reader: Reader,
}

impl Checks {
    /// Checks that send their requests through this client.
    #[must_use]
    pub fn new(outbound: Arc<dyn Outbound>, clock: Arc<dyn Clock>) -> Self {
        let gate = LookupGate {
            name: LOOKUPS.to_owned(),
            places: LOOKUPS_AT_ONCE,
            wait_ms: LOOKUP_WAIT_MS,
        };
        let reader = Reader::new(outbound, clock).lookups(gate);
        Self { reader }
    }
}
