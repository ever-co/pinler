// SPDX-License-Identifier: Apache-2.0
//! The file in which a site says what crawlers may read, after RFC 9309.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::address::path_and_query;
use crate::pattern::{Pattern, comparable};

/// How much of the file is read, as the standard asks for at least.
pub const MOST_BYTES: usize = 512 * 1024;
const MOST_SITEMAPS: usize = 1_000;

/// What the file says about one address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    /// Whether the crawler may read it.
    pub is_allowed: bool,
    /// The rule that decided, as it was written. None: no rule speaks about it.
    pub rule: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Rule {
    allows: bool,
    pattern: Pattern,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct Group {
    /// The names of the crawlers, in lower case.
    crawlers: Vec<String>,
    rules: Vec<Rule>,
    delay_ms: Option<u64>,
}

/// The rules of one host for crawlers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Robots {
    groups: Vec<Group>,
    sitemaps: Vec<String>,
    /// Whether nothing may be read, because the host could not say what may.
    is_closed: bool,
}

impl Robots {
    /// A host without rules.
    #[must_use]
    pub fn open() -> Self {
        Self::default()
    }

    /// A host that could not answer. Nothing of it is read until it can.
    #[must_use]
    pub fn closed() -> Self {
        Self {
            is_closed: true,
            ..Self::default()
        }
    }

    /// What an answer for the file means: a file that is not there allows everything, a server in trouble nothing.
    #[must_use]
    pub fn of_answer(status: u16, body: &[u8]) -> Self {
        match status {
            200..=299 => Self::parse(body),
            429 | 500..=599 => Self::closed(),
            _ => Self::open(),
        }
    }

    /// Reads the file. A line nobody understands is left out, and the rest counts.
    #[must_use]
    pub fn parse(body: &[u8]) -> Self {
        let body = &body[..body.len().min(MOST_BYTES)];
        let text = String::from_utf8_lossy(body);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let mut read = Self::default();
        let mut names_crawlers = false;
        for line in text.split(['\r', '\n']) {
            let Some((name, value)) = field(line) else {
                continue;
            };
            if name == "sitemap" {
                read.add_sitemap(value);
                continue;
            }
            if name == "user-agent" {
                read.name_crawler(value, names_crawlers);
                names_crawlers = true;
                continue;
            }
            names_crawlers = false;
            if let Some(group) = read.groups.last_mut() {
                group.take(&name, value);
            }
        }
        read
    }

    fn add_sitemap(&mut self, value: &str) {
        let is_new = !self.sitemaps.iter().any(|known| known == value);
        if is_new && !value.is_empty() && self.sitemaps.len() < MOST_SITEMAPS {
            self.sitemaps.push(value.to_owned());
        }
    }

    /// Names that follow each other share the rules after them.
    fn name_crawler(&mut self, value: &str, continues: bool) {
        if !continues {
            self.groups.push(Group::default());
        }
        if let Some(group) = self.groups.last_mut() {
            group.crawlers.push(crawler_name(value));
        }
    }

    /// The addresses of sitemaps the file names, as they were written.
    #[must_use]
    pub fn sitemaps(&self) -> &[String] {
        &self.sitemaps
    }

    /// Whether the host could not say what may be read.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.is_closed
    }

    /// Whether the file has rules for this crawler by its name, and not only for all.
    #[must_use]
    pub fn names(&self, crawler: &str) -> bool {
        let name = crawler.to_ascii_lowercase();
        self.groups.iter().any(|group| group.is_for(&name))
    }

    /// The groups for a crawler: those with its name together, else those for all.
    fn groups_for(&self, crawler: &str) -> Vec<&Group> {
        let name = crawler.to_ascii_lowercase();
        let named: Vec<&Group> = self.groups.iter().filter(|one| one.is_for(&name)).collect();
        if !named.is_empty() {
            return named;
        }
        self.groups.iter().filter(|one| one.is_for("*")).collect()
    }

    /// Whether a crawler may read an address. The longest rule that fits decides, and of two equal ones the kind one.
    #[must_use]
    pub fn verdict(&self, crawler: &str, url: &Url) -> Verdict {
        if self.is_closed {
            return Verdict {
                is_allowed: false,
                rule: None,
            };
        }
        let path = comparable(&path_and_query(url));
        let rules = self.groups_for(crawler).into_iter().flat_map(|g| &g.rules);
        let fitting = rules.filter(|rule| rule.pattern.fits_comparable(&path));
        let decides = fitting.max_by_key(|rule| (rule.pattern.weight(), rule.allows));
        Verdict {
            is_allowed: decides.is_none_or(|rule| rule.allows),
            rule: decides.map(Rule::written),
        }
    }

    /// How long the site asks this crawler to wait between two requests.
    #[must_use]
    pub fn delay_ms(&self, crawler: &str) -> Option<u64> {
        let delays = self.groups_for(crawler).into_iter().map(|g| g.delay_ms);
        delays.flatten().max()
    }
}

impl Rule {
    fn written(&self) -> String {
        let kind = if self.allows { "Allow" } else { "Disallow" };
        format!("{kind}: {}", self.pattern.as_str())
    }
}

impl Group {
    fn is_for(&self, crawler: &str) -> bool {
        self.crawlers.iter().any(|name| name == crawler)
    }

    fn take(&mut self, name: &str, value: &str) {
        match name {
            // An empty value speaks about no path.
            "allow" | "disallow" if !value.is_empty() => self.rules.push(Rule {
                allows: name == "allow",
                pattern: Pattern::new(value),
            }),
            "crawl-delay" => self.delay_ms = milliseconds(value).or(self.delay_ms),
            _ => {}
        }
    }
}

fn field(line: &str) -> Option<(String, &str)> {
    let said = line.split('#').next().unwrap_or_default();
    let (name, value) = said.split_once(':')?;
    let name = name.trim().to_ascii_lowercase();
    Some((name, value.trim()))
}

/// The name up to its version: `ExampleBot/2.1` is `examplebot`.
fn crawler_name(value: &str) -> String {
    let allowed = |character: &char| character.is_ascii_alphabetic() || "-_".contains(*character);
    if value.starts_with('*') {
        return "*".to_owned();
    }
    let name: String = value.chars().take_while(allowed).collect();
    name.to_ascii_lowercase()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range is checked in front"
)]
fn milliseconds(seconds: &str) -> Option<u64> {
    let seconds: f64 = seconds.parse().ok()?;
    let is_sane = (0.0..=86_400.0).contains(&seconds);
    is_sane.then_some((seconds * 1000.0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOT: &str = "EverPinler";

    fn allows(file: &str, path: &str) -> bool {
        let url = Url::parse("https://example.com").expect("an address");
        let url = url.join(path).expect("a path");
        Robots::parse(file.as_bytes()).verdict(BOT, &url).is_allowed
    }

    #[test]
    fn a_crawler_follows_the_rules_for_its_name_alone() {
        let file = "User-agent: *\nDisallow: /\n\nUser-agent: everpinler/0.1\nDisallow: /private\n";
        assert!(allows(file, "/shop"));
        assert!(!allows(file, "/private/a"));
        assert!(Robots::parse(file.as_bytes()).names(BOT));
        assert!(!allows("User-agent: *\nDisallow: /", "/shop"));
        assert!(allows("User-agent: OtherBot\nDisallow: /", "/shop"));
    }

    #[test]
    fn names_in_a_row_share_their_rules() {
        let file =
            "User-agent: a\nUser-agent: EverPinler\n\nDisallow: /x\nUser-agent: b\nDisallow: /y";
        assert!(!allows(file, "/x"));
        assert!(allows(file, "/y"));
        let twice = "User-agent: EverPinler\nDisallow: /x\nUser-agent: EverPinler\nDisallow: /y";
        assert!(!allows(twice, "/x") && !allows(twice, "/y"));
    }

    #[test]
    fn the_longest_rule_decides() {
        let file =
            "User-agent: *\nAllow: /p\nDisallow: /\nDisallow: /page$\nAllow: /page$\nDisallow:";
        assert!(allows(file, "/page"));
        assert!(!allows(file, "/other"));
        let url = Url::parse("https://example.com/other").expect("an address");
        let verdict = Robots::parse(file.as_bytes()).verdict(BOT, &url);
        assert_eq!(verdict.rule.as_deref(), Some("Disallow: /"));
    }

    #[test]
    fn the_file_itself_is_read_with_its_mistakes() {
        let file =
            "\u{feff}USER-AGENT : * # all\r\ndisallow:/a#b\rnonsense\r\nCrawl-delay: 1.5\r\n";
        assert!(!allows(file, "/a"));
        let robots = Robots::parse(file.as_bytes());
        assert_eq!(robots.delay_ms(BOT), Some(1500));
        assert_eq!(
            Robots::parse(b"User-agent: *\nCrawl-delay: soon").delay_ms(BOT),
            None
        );
        assert!(allows("Disallow: /", "/a"), "a rule without a crawler");
    }

    #[test]
    fn sitemaps_stand_outside_the_groups() {
        let file = "Sitemap: https://example.com/a.xml\nUser-agent: x\nSitemap: /b.xml\nDisallow: /\nSitemap: /b.xml";
        let robots = Robots::parse(file.as_bytes());
        assert_eq!(robots.sitemaps(), ["https://example.com/a.xml", "/b.xml"]);
    }

    #[test]
    fn a_missing_file_opens_the_site_and_a_server_in_trouble_closes_it() {
        let url = Url::parse("https://example.com/").expect("an address");
        let allows = |status| Robots::of_answer(status, b"").verdict(BOT, &url).is_allowed;
        assert!(allows(200) && allows(404) && allows(403));
        assert!(!allows(503) && !allows(429));
    }

    #[test]
    fn only_the_start_of_a_huge_file_counts() {
        let mut file = "#".repeat(MOST_BYTES);
        file.push_str("\nUser-agent: *\nDisallow: /");
        assert!(allows(&file, "/a"));
    }
}
