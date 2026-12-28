// SPDX-License-Identifier: Apache-2.0
//! The live robots file of a site, as it is written.

use ever_pinler_page_reader::address::{led_to, site_of};
use ever_pinler_page_reader::{Budget, Failure, Longest, Wanted};
use url::Url;

use crate::{Checks, Refused, limits};

/// How many redirects are followed, to another site too.
const REDIRECTS: usize = 5;

const ROBOTS: Wanted = Wanted {
    accept: "text/plain,*/*;q=0.5",
    body: Some(Longest::PAGE),
};

/// A robots file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RobotsFile {
    /// The address the text came from.
    pub source: String,
    /// The status of the answer.
    pub status: u16,
    /// The text. A site without the file has an empty one.
    pub text: String,
}

impl Checks {
    /// Reads the robots file of the site an address belongs to.
    ///
    /// # Errors
    ///
    /// The file cannot be read. The sentence says why.
    pub async fn robots_file(&self, site: &Url) -> Result<RobotsFile, Refused> {
        let budget = Budget::new(&self.reader, limits::PAGE);
        Ok(read(site, &budget).await?)
    }
}

async fn read(site: &Url, budget: &Budget<'_>) -> Result<RobotsFile, Failure> {
    let mut url = site.join("/robots.txt").map_err(|_| Failure::NoAddress)?;
    for _ in 0..=REDIRECTS {
        let answer = budget.ask(&url, &site_of(&url), ROBOTS).await?;
        if let Some(place) = answer.location().filter(|_| answer.is_redirect()) {
            url = led_to(&place, &url)?;
            continue;
        }
        let status = answer.status;
        let is_missing = matches!(status, 404 | 410);
        if !is_missing && !answer.is_success() {
            let sentence = format!(
                "robots.txt returned HTTP {status}. Crawlers treat a server error as a full block."
            );
            return Err(Failure::said(sentence));
        }
        return Ok(RobotsFile {
            source: url.to_string(),
            status,
            text: if is_missing {
                String::new()
            } else {
                answer.text()
            },
        });
    }
    let sentence = format!("robots.txt redirects more than {REDIRECTS} times.");
    Err(Failure::said(sentence))
}
