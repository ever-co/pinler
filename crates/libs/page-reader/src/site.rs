// SPDX-License-Identifier: Apache-2.0
//! Reads pages of one site, by the rules its robots file sets for the crawler.

use std::collections::HashMap;
use std::time::Duration;

use ever_pinler_crawler::address::origin;
use ever_pinler_crawler::robots;
use ever_pinler_robots_report::{Parsed, parse, verdict};
use url::Url;

use crate::address::{check_scope, is_on, led_to};
use crate::{Answer, Budget, Failure, LONGEST_CRAWL_DELAY_SECONDS, Longest, ROBOTS_TOKEN, Wanted};

/// How many redirects are followed to a robots file.
const ROBOTS_REDIRECTS: usize = 4;
/// How many redirects are followed to a page.
const PAGE_REDIRECTS: usize = 4;
const LONGEST_DELAY: Duration = Duration::from_secs(LONGEST_CRAWL_DELAY_SECONDS as u64);
const ACCEPT_PAGE: &str = "text/html,text/plain;q=0.8";

/// A page to read.
pub const PAGE: Wanted = Wanted {
    accept: ACCEPT_PAGE,
    body: Some(Longest::PAGE),
};

/// The reader of one site. The robots file of each of its hosts is read once.
pub struct Site<'a> {
    name: String,
    budget: &'a Budget<'a>,
    hosts: HashMap<String, Host>,
}

struct Host {
    robots: Robots,
    last_read: Option<Duration>,
}

/// What the robots file of a host says. A person who tests the file with the robots tool reads the same rules.
#[derive(Default)]
struct Robots {
    rules: Parsed,
    /// The wait it asks this crawler for, which belongs to the names right above that line. The rules above follow
    /// RFC 9309, where a delay does not end the names of a group, so there the delay of the next group could hide it.
    delay: Option<Duration>,
    /// The addresses of sitemaps as they are written, wrong ones too.
    sitemaps: Vec<String>,
}

impl Robots {
    fn read(body: &[u8]) -> Self {
        let lines = robots::Robots::parse(body);
        Self {
            rules: parse(&String::from_utf8_lossy(body)),
            delay: lines.delay_ms(ROBOTS_TOKEN).map(Duration::from_millis),
            sitemaps: lines.sitemaps().to_vec(),
        }
    }
}

impl<'a> Site<'a> {
    /// A reader of the site with this name and of every name below it.
    #[must_use]
    pub fn new(name: String, budget: &'a Budget<'a>) -> Self {
        Self {
            name,
            budget,
            hosts: HashMap::new(),
        }
    }

    /// The site it reads.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The sitemaps the robots file of a host names, as they are written there.
    ///
    /// # Errors
    ///
    /// The robots file cannot be read.
    pub async fn declared_sitemaps(&mut self, url: &Url) -> Result<Vec<String>, Failure> {
        let host = self.host(url).await?;
        Ok(host.robots.sitemaps.clone())
    }

    /// Reads a page and follows its redirects on the site. The robots file is asked for every address on the way.
    ///
    /// # Errors
    ///
    /// The page may not be read, leads to another site or gave no answer.
    pub async fn read(&mut self, start: &Url, wanted: Wanted) -> Result<Answer, Failure> {
        let mut url = start.clone();
        for _ in 0..=PAGE_REDIRECTS {
            check_scope(&url, &self.name)?;
            self.wait_for_turn(&url).await?;
            let answer = self.budget.ask(&url, &self.name, wanted).await?;
            if !matches!(answer.status, 301 | 302 | 303 | 307 | 308) {
                return Ok(answer);
            }
            let place = answer.location();
            let place = place.ok_or(Failure::said("Redirect is missing its destination."))?;
            url = led_to(&place, &url)?;
            if !is_on(&url, &self.name) {
                return Err(Failure::OtherSite(url));
            }
        }
        Err(Failure::said("Page exceeds redirect limit."))
    }

    /// Asks the robots file whether the page may be read, and waits as long as it asks for.
    async fn wait_for_turn(&mut self, url: &Url) -> Result<(), Failure> {
        let budget = self.budget;
        let host = self.host(url).await?;
        let said = verdict(&host.robots.rules, ROBOTS_TOKEN, url.as_str());
        if !said.allowed {
            return Err(Failure::Disallowed);
        }
        let of_the_group = || {
            let seconds = said.group.and_then(|group| group.crawl_delay);
            Duration::try_from_secs_f64(seconds.unwrap_or_default()).unwrap_or(Duration::MAX)
        };
        let delay = host.robots.delay.unwrap_or_else(of_the_group);
        if delay > LONGEST_DELAY {
            let sentence = "This site requests a crawl delay beyond the interactive scan budget.";
            return Err(Failure::said(sentence));
        }
        let next = host.last_read.map(|last| last + delay);
        let pause = next.map(|next| next.saturating_sub(budget.now()));
        if let Some(pause) = pause.filter(|pause| !pause.is_zero()) {
            budget.wait(pause).await?;
        }
        host.last_read = Some(budget.now());
        Ok(())
    }

    /// What is known of a host. Its robots file is read once.
    async fn host(&mut self, url: &Url) -> Result<&mut Host, Failure> {
        let name = origin(url);
        if !self.hosts.contains_key(&name) {
            let robots = self.read_robots(url).await?;
            let last_read = None;
            let host = Host { robots, last_read };
            self.hosts.insert(name.clone(), host);
        }
        let host = self.hosts.get_mut(&name);
        host.ok_or(Failure::NoAddress)
    }

    async fn read_robots(&self, page: &Url) -> Result<Robots, Failure> {
        let mut url = page.join("/robots.txt").map_err(|_| Failure::NoAddress)?;
        let mut answer = self.budget.ask(&url, &self.name, PAGE).await?;
        for _ in 0..ROBOTS_REDIRECTS {
            let place = answer.location().filter(|_| answer.is_redirect());
            let Some(place) = place else {
                break;
            };
            url = led_to(&place, &url)?;
            check_scope(&url, &self.name)?;
            answer = self.budget.ask(&url, &self.name, PAGE).await?;
        }
        match answer.status {
            200 => Ok(Robots::read(&answer.body)),
            201..=299 | 404 | 410 => Ok(Robots::default()),
            _ => {
                let sentence = "Unable to establish crawl permissions from robots.txt.";
                Err(Failure::said(sentence))
            }
        }
    }
}
