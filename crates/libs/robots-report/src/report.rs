// SPDX-License-Identifier: Apache-2.0
//! A robots file read and tested against paths and crawlers.

use std::collections::HashMap;

use ever_pinler_text_rules::characters::trim;
use serde::Serialize;

use crate::decide::{Requested, Rules, is_open, obeyed};
use crate::parse::{Group, Issue, Parsed, Rule, SitemapLine, parse};

/// The crawlers a file is tested for when nobody names any. `EverPinler` is the crawler of the product.
pub const DEFAULT_CRAWLERS: [&str; 14] = [
    "Googlebot",
    "Googlebot-Image",
    "Bingbot",
    "DuckDuckBot",
    "Applebot",
    "GPTBot",
    "OAI-SearchBot",
    "ChatGPT-User",
    "ClaudeBot",
    "Claude-SearchBot",
    "PerplexityBot",
    "Google-Extended",
    "CCBot",
    "EverPinler",
];
const DEFAULT_PATHS: [&str; 1] = ["/"];
/// How much text of paths the rules of one report are held against, in bytes. The files of real sites stay far under it;
/// a file and paths made to keep a server busy do not.
const MOST_WORK: usize = 2_000_000_000;

/// The file has too many rules for so many long paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "This robots.txt has too many rules to test all these paths at once. Send fewer or shorter paths."
)]
pub struct TooMuchWork;

/// Whether one crawler may fetch a path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrawlerResult {
    /// The crawler, as it was asked for.
    pub crawler: String,
    /// Whether it may.
    pub allowed: bool,
    /// The rule that decided, as it was written, such as `Disallow: /cart`. None: no rule fits.
    pub rule_text: Option<String>,
    /// The line of that rule.
    pub line: Option<usize>,
}

/// One path and what each crawler may do with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MatrixRow {
    /// The path, as it was asked for.
    pub path: String,
    /// The crawlers, in the order they were asked for.
    pub results: Vec<CrawlerResult>,
}

/// A file, what it says, and what crawlers may fetch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// The file.
    pub text: String,
    /// Its groups.
    pub groups: Vec<Group>,
    /// The sitemaps it names.
    pub sitemaps: Vec<SitemapLine>,
    /// Its problems.
    pub issues: Vec<Issue>,
    /// What each crawler may fetch.
    pub matrix: Vec<MatrixRow>,
}

/// Reads a robots file and tests it. Without a path that says something it tests `/`, and without a crawler
/// [`DEFAULT_CRAWLERS`].
pub fn report(text: &str, paths: &[String], crawlers: &[String]) -> Result<Report, TooMuchWork> {
    let parsed = parse(text);
    let paths = named_or(paths, &DEFAULT_PATHS);
    let crawlers = named_or(crawlers, &DEFAULT_CRAWLERS);
    let tests = Tests::of(&parsed, &paths, &crawlers);
    if tests.work() > MOST_WORK {
        return Err(TooMuchWork);
    }
    let matrix = tests.matrix();
    Ok(Report {
        text: text.to_owned(),
        groups: parsed.groups,
        sitemaps: parsed.sitemaps,
        issues: parsed.issues,
        matrix,
    })
}

fn named_or<'a>(named: &'a [String], usual: &[&'a str]) -> Vec<&'a str> {
    let named = without_blanks(named.iter().map(String::as_str));
    if named.is_empty() {
        return usual.to_vec();
    }
    named
}

fn without_blanks<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    texts.map(trim).filter(|text| !text.is_empty()).collect()
}

/// Tests every path against every crawler.
#[must_use]
pub fn matrix(parsed: &Parsed, paths: &[&str], crawlers: &[&str]) -> Vec<MatrixRow> {
    Tests::of(parsed, paths, crawlers).matrix()
}

/// What is tested. Each rule is read once and held against each path once, however many crawlers obey it.
struct Tests<'a> {
    crawlers: Vec<(&'a str, usize)>,
    /// The groups some crawler obeys together, each set once.
    obeyed: Vec<Vec<usize>>,
    rules: Rules<'a>,
    paths: Vec<(&'a str, Option<Requested>)>,
}

impl<'a> Tests<'a> {
    fn of(parsed: &'a Parsed, paths: &[&'a str], crawlers: &[&'a str]) -> Self {
        let mut sets: Vec<Vec<usize>> = Vec::new();
        let mut places = HashMap::new();
        let crawlers = crawlers.iter().map(|crawler| {
            let groups = obeyed(&parsed.groups, crawler);
            let place = *places.entry(groups.clone()).or_insert_with(|| {
                sets.push(groups);
                sets.len() - 1
            });
            (*crawler, place)
        });
        let crawlers = crawlers.collect();
        let rules = Rules::of(&parsed.groups, &sets.concat());
        let paths = without_blanks(paths.iter().copied()).into_iter();
        Self {
            crawlers,
            obeyed: sets,
            rules,
            paths: paths.map(|path| (path, Requested::of(path))).collect(),
        }
    }

    /// How much text the rules are held against, when each fits nowhere.
    fn work(&self) -> usize {
        let paths = self.paths.iter().filter_map(|(_, path)| path.as_ref());
        let long: usize = paths.map(Requested::len).sum();
        long.saturating_mul(self.rules.count())
    }

    fn matrix(&self) -> Vec<MatrixRow> {
        let row = |(path, requested): &(&str, Option<Requested>)| {
            let fitting = requested.as_ref().map(|path| self.rules.held_against(path));
            let decide = |groups: &Vec<usize>| fitting.as_ref()?.decide(groups);
            let decided: Vec<Option<&Rule>> = self.obeyed.iter().map(decide).collect();
            let results = self.crawlers.iter();
            MatrixRow {
                path: (*path).to_owned(),
                results: results
                    .map(|(crawler, place)| result(crawler, decided[*place]))
                    .collect(),
            }
        };
        self.paths.iter().map(row).collect()
    }
}

fn result(crawler: &str, rule: Option<&Rule>) -> CrawlerResult {
    CrawlerResult {
        crawler: crawler.to_owned(),
        allowed: is_open(rule),
        rule_text: rule.map(|rule| format!("{}: {}", rule.kind.label(), rule.path)),
        line: rule.map(|rule| rule.line),
    }
}
