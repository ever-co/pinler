// SPDX-License-Identifier: Apache-2.0
//! Opens the page somebody names, wherever its redirects lead.

use ever_pinler_page_reader::address::{site_of, without_fragment};
use ever_pinler_page_reader::{Answer, Budget, Failure, PAGE, Site};
use url::Url;

/// How many sites the redirects of one page may cross.
const SITES: usize = 4;
const NO_HTML: &str = "The address did not return an HTML page.";

/// A page as it was read.
#[derive(Debug, Clone)]
pub(crate) struct Page {
    pub(crate) asked: Url,
    /// The address that answered, without the part after `#`.
    pub(crate) url: Url,
    pub(crate) answer: Answer,
    /// The addresses on other sites the redirects led to.
    pub(crate) other_sites: Vec<String>,
}

impl Page {
    /// Reads a page. The robots file of each site on the way is obeyed.
    pub(crate) async fn open(start: &Url, budget: &Budget<'_>) -> Result<Self, Failure> {
        let mut other_sites = Vec::new();
        let mut url = start.clone();
        for _ in 0..SITES {
            match Site::new(site_of(&url), budget).read(&url, PAGE).await {
                Ok(answer) => return Ok(Self::of(start, answer, other_sites)),
                Err(Failure::OtherSite(target)) => {
                    other_sites.push(target.to_string());
                    url = target;
                }
                Err(failure) => return Err(failure),
            }
        }
        let sentence = "The address redirects across too many sites.";
        Err(Failure::said(sentence))
    }

    /// Reads a page of a site that is checked. A page that leads to another site is not read.
    pub(crate) async fn of_site(start: &Url, site: &mut Site<'_>) -> Result<Self, Failure> {
        let answer = site.read(start, PAGE).await?;
        Ok(Self::of(start, answer, Vec::new()))
    }

    fn of(start: &Url, answer: Answer, other_sites: Vec<String>) -> Self {
        Self {
            asked: start.clone(),
            url: without_fragment(answer.url.clone()),
            answer,
            other_sites,
        }
    }

    /// Refuses an answer that is no page to look at.
    pub(crate) fn require_html(&self) -> Result<(), Failure> {
        if !self.answer.is_success() {
            return Err(Failure::said(status_sentence(self.answer.status)));
        }
        if !self.answer.is_html() {
            return Err(Failure::said(NO_HTML));
        }
        Ok(())
    }
}

/// A site behind a firewall often answers 401 or 403 to a crawler, which reads like a broken page.
fn status_sentence(status: u16) -> String {
    if matches!(status, 401 | 403) {
        return format!(
            "The site answered HTTP {status} and did not let Pinler read the page. If a firewall or bot protection is in front of it, allow the EverPinler user agent."
        );
    }
    format!("The page returned HTTP {status}.")
}
