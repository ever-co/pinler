// SPDX-License-Identifier: Apache-2.0
//! Reads a page from its own site, and only there, so an address found in an answer can never make the server fetch
//! somewhere else.

use ever_pinler_page_reader::one_page::{self, OnePage};
use ever_pinler_plugin_api::outbound::Outbound;

use crate::tables::kinds::PageState;

/// A page as it came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadPage {
    pub(crate) state: PageState,
    /// The address the page was read from, after any redirects on the same site.
    pub(crate) url: String,
    /// The source of a found page.
    pub(crate) source: String,
}

impl ReadPage {
    fn without_source(state: PageState, url: String) -> Self {
        Self {
            state,
            url,
            source: String::new(),
        }
    }
}

/// The page at an address, followed through redirects on its own site.
pub(crate) async fn read(outbound: &dyn Outbound, url: &str) -> ReadPage {
    read_within(outbound, url, url).await
}

/// The page at an address, as long as it stays on the site of another one.
pub(crate) async fn read_within(outbound: &dyn Outbound, url: &str, site: &str) -> ReadPage {
    match one_page::read(outbound, url, site).await {
        OnePage::Found { url, body, .. } => ReadPage {
            state: PageState::Found,
            url,
            source: body,
        },
        OnePage::Gone { url } => ReadPage::without_source(PageState::Gone, url),
        OnePage::Unreadable => ReadPage::without_source(PageState::Unreadable, url.to_owned()),
    }
}
