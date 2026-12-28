// SPDX-License-Identifier: Apache-2.0
//! The headings of a page as an outline.

use std::fmt::Write as _;

use ever_pinler_page_reader::Budget;
use ever_pinler_page_reader::html::{Tree, attribute, text_of};
use ever_pinler_page_reader::text::cut;
use serde::Serialize;
use url::Url;

use crate::page::Page;
use crate::{Checks, Finding, Refused, limits, most};

const NAMES: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];
/// The most of a heading or a title that is kept, in units of UTF-16. No page a person wrote has a longer one, and a
/// page made to break the check cannot nest one long text in five hundred headings.
const LONGEST_TEXT: usize = 2_000;
/// How many skipped levels are listed.
const SKIPS: usize = 10;

/// A heading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Heading {
    /// From 1 to 6.
    pub level: u8,
    /// Its text on one line.
    pub text: String,
    /// Its name for links on the page.
    pub id: Option<String>,
}

/// The outline in three forms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outline {
    /// Two spaces for every level.
    pub text: String,
    /// A nested list.
    pub markdown: String,
    /// A nested list with links to the headings that have a name.
    pub html: String,
}

/// The headings of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageOutline {
    /// The address that was asked for.
    pub url: String,
    /// The address that answered.
    pub final_url: String,
    /// Its status.
    pub status: u16,
    /// The title of the page.
    pub title: Option<String>,
    /// The headings in the order of the page.
    pub headings: Vec<Heading>,
    /// Whether the page has more headings than are listed.
    pub limited: bool,
    /// The headings as an outline.
    pub outline: Outline,
    /// What is wrong with them.
    pub findings: Vec<Finding>,
}

impl Checks {
    /// Reads the headings of a page.
    ///
    /// # Errors
    ///
    /// The page cannot be read. The sentence says why.
    pub async fn outline(&self, page: &Url) -> Result<PageOutline, Refused> {
        let budget = Budget::new(&self.reader, limits::PAGE);
        let page = Page::open(page, &budget).await?;
        page.require_html()?;
        let tree = budget.tree(&page.answer.text())?;
        Ok(of(&page, &tree))
    }
}

fn of(page: &Page, tree: &Tree) -> PageOutline {
    let title = tree.named(&["title"]).next();
    let title = title.map(|title| text_of(title, LONGEST_TEXT));
    let mut found = tree.named(&NAMES);
    let headings = found.by_ref().take(most::HEADINGS).map(|element| {
        let id = attribute(element.value(), "id");
        Heading {
            level: level(element.value().name()),
            text: text_of(element, LONGEST_TEXT),
            id: (!id.is_empty()).then(|| id.to_owned()),
        }
    });
    let headings: Vec<Heading> = headings.collect();
    PageOutline {
        url: page.asked.to_string(),
        final_url: page.url.to_string(),
        status: page.answer.status,
        title: title.filter(|title| !title.is_empty()),
        limited: found.next().is_some(),
        outline: Outline {
            text: lines(&headings, |heading| heading.text.clone()),
            markdown: lines(&headings, |heading| {
                format!("- {}", in_markdown(&heading.text))
            }),
            html: in_html(&headings),
        },
        findings: findings(&headings),
        headings,
    }
}

fn level(name: &str) -> u8 {
    let place = NAMES.iter().position(|known| *known == name);
    place
        .and_then(|place| u8::try_from(place + 1).ok())
        .unwrap_or(1)
}

fn lines(headings: &[Heading], line: impl Fn(&Heading) -> String) -> String {
    let lines = headings.iter().map(|heading| {
        let indent = "  ".repeat(usize::from(heading.level) - 1);
        indent + &line(heading)
    });
    let lines: Vec<String> = lines.collect();
    lines.join("\n")
}

fn in_markdown(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for sign in text.chars() {
        if matches!(sign, '\\' | '[' | ']' | '*' | '_' | '`') {
            escaped.push('\\');
        }
        escaped.push(sign);
    }
    escaped
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn in_html(headings: &[Heading]) -> String {
    let mut lines = Vec::new();
    let mut open: Vec<u8> = Vec::new();
    for heading in headings {
        while open.last().is_some_and(|level| *level > heading.level) {
            lines.push("</li></ul>".to_owned());
            open.pop();
        }
        if open.last() == Some(&heading.level) {
            lines.push("</li>".to_owned());
        } else {
            lines.push("<ul>".to_owned());
            open.push(heading.level);
        }
        let text = escaped(&heading.text);
        let mut line = "<li>".to_owned();
        let _ = match &heading.id {
            Some(id) => write!(line, "<a href=\"#{}\">{text}</a>", escaped(id)),
            None => write!(line, "{text}"),
        };
        lines.push(line);
    }
    lines.extend(open.iter().map(|_| "</li></ul>".to_owned()));
    lines.join("\n")
}

fn findings(headings: &[Heading]) -> Vec<Finding> {
    let mut findings = Vec::new();
    match headings.iter().filter(|heading| heading.level == 1).count() {
        0 => {
            let message = "The page has no H1. Give it one heading that names its topic.";
            findings.push(Finding::error("no-h1", message));
        }
        1 => {}
        count => {
            let message = format!("The page has {count} H1 headings. Most pages need one.");
            findings.push(Finding::warning("several-h1", message));
        }
    }
    let empty = headings.iter().filter(|heading| heading.text.is_empty());
    let empty = empty.count();
    if empty > 0 {
        let message = format!("{empty} headings have no text.");
        findings.push(Finding::warning("empty-heading", message));
    }
    let pairs = headings.iter().zip(headings.iter().skip(1));
    let skips = pairs.filter(|(before, after)| after.level > before.level + 1);
    findings.extend(skips.take(SKIPS).map(|(before, after)| {
        let text = cut(&after.text, 80);
        let (from, to) = (before.level, after.level);
        let message = format!("H{from} is followed by H{to} \"{text}\", which skips a level.");
        Finding::warning("skipped-level", message)
    }));
    if findings.is_empty() {
        let message = "One H1 and no skipped heading levels.";
        findings.push(Finding::ok("outline-ok", message));
    }
    findings
}
