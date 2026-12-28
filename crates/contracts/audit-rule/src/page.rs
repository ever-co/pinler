// SPDX-License-Identifier: Apache-2.0
//! One address of a site and what came back for it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::document::Document;

/// How the crawl came to know an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FoundBy {
    /// The crawl began here.
    Start,
    /// A page of the site links to it.
    Link,
    /// Only a sitemap names it so far.
    Sitemap,
}

/// One step of a redirect: the address that answered with another one, and its status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Hop {
    /// The address that led on.
    pub address: Url,
    /// Its status, such as 301.
    pub status: u16,
}

/// Why no answer came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// The name of the host leads nowhere.
    NameNotFound,
    /// No connection was made, or it ended before the answer was complete.
    NotReached,
    /// The answer took longer than the crawl waits.
    TooSlow,
    /// The certificate is not valid for this host.
    Certificate,
    /// The host, the port or the kind of address is one a crawl never opens.
    NotAllowed,
    /// Something else.
    Other,
}

/// What became of one address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// An HTML page, read.
    Read,
    /// It answered with success, and what it sent is no HTML.
    NotHtml,
    /// It answered with a status that is no success.
    Refused,
    /// A redirect leads to another site, or out of what the crawl may read.
    LeadsAway,
    /// The redirects come back to an address they began with.
    RedirectLoop,
    /// The redirects lead on more often than a crawl follows.
    TooManyRedirects,
    /// A redirect leads to an address the crawl reads by itself, see [`Page::leads_to`].
    Redirected,
    /// A redirect names no address that can be read.
    BrokenRedirect,
    /// The rules of the site for crawlers leave this address out.
    RobotsRefused,
    /// No answer came, see [`Page::trouble`].
    NoAnswer,
}

/// The last answer of an address, after its redirects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Answer {
    /// The status.
    pub status: u16,
    /// The kind of content, in lower case and without parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// How many bytes of the body were read, unpacked.
    pub bytes: u64,
    /// Whether the body is longer than a crawl reads.
    #[serde(default)]
    pub is_cut: bool,
    /// Milliseconds from the request to the first part of the answer. Lookup and connection count.
    pub first_byte_ms: u32,
    /// Milliseconds from the request to the end of the body.
    pub whole_ms: u32,
}

/// One address of a site, as the crawl found it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Page {
    /// The address that was asked.
    pub asked: Url,
    /// The address that answered, after redirects. The one that was asked when nobody answered.
    pub address: Url,
    /// How the crawl came to know it.
    pub found_by: FoundBy,
    /// How many links lead here from the start. None: only a sitemap names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<u16>,
    /// Whether a sitemap of the site names it, by the address that was asked or by the one that answered.
    #[serde(default)]
    pub listed: bool,
    /// What became of it.
    pub outcome: Outcome,
    /// Why no answer came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<Trouble>,
    /// The addresses that led here, in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redirects: Vec<Hop>,
    /// Where a redirect leads when the crawl did not follow it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leads_to: Option<String>,
    /// The last answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// What an HTML page holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<Document>,
}

impl Page {
    /// An address before anybody asked it.
    #[must_use]
    pub fn unanswered(asked: Url, found_by: FoundBy, depth: Option<u16>) -> Self {
        Self {
            address: asked.clone(),
            asked,
            found_by,
            depth,
            listed: false,
            outcome: Outcome::NoAnswer,
            trouble: None,
            redirects: Vec::new(),
            leads_to: None,
            answer: None,
            document: None,
        }
    }

    /// The status of the last answer.
    #[must_use]
    pub fn status(&self) -> Option<u16> {
        self.answer.as_ref().map(|answer| answer.status)
    }
}
