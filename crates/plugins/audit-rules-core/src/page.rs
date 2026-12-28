// SPDX-License-Identifier: Apache-2.0
//! The rules that look at one page.

use std::collections::BTreeSet;

use ever_pinler_audit_rule_api::{
    Document, Issue, Outcome, Page, PartKind, RobotsMark, Trouble, same_page,
};

use crate::book::{self, Text};
use crate::words::{characters, count, quote};

/// The longest title that is shown whole.
const LONGEST_TITLE: usize = 60;
const SHORTEST_TITLE: usize = 15;
const LONGEST_DESCRIPTION: usize = 160;
const SHORTEST_DESCRIPTION: usize = 50;
const FEWEST_WORDS: u32 = 200;
const MOST_LINKS: usize = 1_000;
const DEEPEST: u16 = 4;
const SLOWEST_MS: u32 = 1_000;
const HEAVIEST: u64 = 1024 * 1024;
const LONGEST_ADDRESS: usize = 115;
/// How many parts an issue names before it only counts.
const NAMED: usize = 5;

/// The issues of one page, in the order of the rules.
pub(crate) fn check(page: &Page) -> Vec<Issue> {
    let mut found = Found {
        page,
        issues: Vec::new(),
    };
    found.answer();
    found.redirects();
    if let Some(document) = &page.document {
        found.indexing(document);
        found.titles(document);
        found.descriptions(document);
        found.headings(document);
        found.content(document);
        found.links(document);
        found.images(document);
        found.data(document);
        found.languages(document);
        found.experience(document);
    }
    found.speed();
    found.address();
    found.issues
}

struct Found<'a> {
    page: &'a Page,
    issues: Vec<Issue>,
}

impl Found<'_> {
    fn add(&mut self, rule: &Text, evidence: impl Into<String>) -> &mut Issue {
        let issue = rule.issue(&self.page.address, evidence);
        self.issues.push(issue);
        let last = self.issues.len() - 1;
        &mut self.issues[last]
    }

    fn answer(&mut self) {
        let page = self.page;
        if let Some(trouble) = page.trouble {
            self.add(&book::NO_ANSWER, trouble_sentence(trouble));
            return;
        }
        let status = page.answer.as_ref().map(|answer| answer.status);
        match (page.outcome, status) {
            (Outcome::Refused, Some(status @ 400..500)) => {
                self.add(&book::CLIENT_ERROR, format!("It answered HTTP {status}."));
            }
            (Outcome::Refused, Some(status @ 500..600)) => {
                self.add(&book::SERVER_ERROR, format!("It answered HTTP {status}."));
            }
            (Outcome::RobotsRefused, _) if page.depth.is_some() => {
                self.add(
                    &book::ROBOTS_REFUSED,
                    "robots.txt forbids it, and a page of the site links to it.",
                );
            }
            _ => {}
        }
    }

    fn redirects(&mut self) {
        let page = self.page;
        let hops = page.redirects.len();
        let leads_to = page.leads_to.clone().unwrap_or_default();
        match page.outcome {
            Outcome::RedirectLoop => {
                self.add(
                    &book::REDIRECT_LOOP,
                    format!("After {hops} redirects it comes back to {leads_to}."),
                );
            }
            Outcome::TooManyRedirects => {
                self.add(
                    &book::REDIRECT_TOO_MANY,
                    format!("It redirected {hops} times and still went on."),
                );
            }
            Outcome::BrokenRedirect => {
                self.add(
                    &book::REDIRECT_BROKEN,
                    format!("The redirect names {}.", quote(&leads_to)),
                );
            }
            Outcome::LeadsAway => {
                self.add(&book::REDIRECT_AWAY, format!("It redirects to {leads_to}."));
            }
            _ if hops >= 2 => {
                let last = page
                    .leads_to
                    .clone()
                    .unwrap_or_else(|| page.address.to_string());
                self.add(
                    &book::REDIRECT_CHAIN,
                    format!("It takes {hops} redirects to reach {last}."),
                );
            }
            _ => {}
        }
        let temporary = page
            .redirects
            .iter()
            .find(|hop| matches!(hop.status, 302 | 303 | 307));
        if let Some(hop) = temporary {
            let evidence = format!(
                "{} answers {} instead of 301 or 308.",
                hop.address, hop.status
            );
            self.add(&book::REDIRECT_TEMPORARY, evidence);
        }
    }

    fn indexing(&mut self, document: &Document) {
        if let Some(refresh) = &document.refresh {
            self.add(
                &book::META_REFRESH,
                format!("The page says refresh {}.", quote(refresh)),
            );
        }
        let marks = document.robots.iter();
        let mut for_all =
            marks.filter(|mark| mark.crawler == "robots" || mark.crawler.contains("bot"));
        if let Some(mark) = for_all.clone().find(|mark| mark.keeps_out()) {
            let evidence = format!("The {} says {}.", mark_place(mark), mark.words.join(", "));
            self.add(&book::NOINDEX, evidence);
        }
        if let Some(mark) = for_all.find(|mark| mark.follows_none()) {
            let evidence = format!("The {} says {}.", mark_place(mark), mark.words.join(", "));
            self.add(&book::NOFOLLOW_PAGE, evidence);
        }
        self.canonicals(document);
    }

    fn canonicals(&mut self, document: &Document) {
        let page = self.page;
        if document.canonicals.is_empty() {
            self.add(
                &book::CANONICAL_MISSING,
                "Neither the page nor its headers name a canonical address.",
            );
            return;
        }
        let unreadable = document
            .canonicals
            .iter()
            .find(|canonical| canonical.address.is_none());
        if let Some(canonical) = unreadable {
            self.add(
                &book::CANONICAL_UNREADABLE,
                format!("The canonical link says {}.", quote(&canonical.written)),
            );
        }
        let addresses: BTreeSet<String> = document
            .canonicals
            .iter()
            .filter_map(|canonical| canonical.address.as_ref())
            .map(|address| address[..url::Position::AfterQuery].to_owned())
            .collect();
        if addresses.len() > 1 {
            let named: Vec<String> = addresses.iter().cloned().collect();
            self.add(
                &book::CANONICAL_SEVERAL,
                format!("It names {}.", named.join(" and ")),
            );
            return;
        }
        let Some(canonical) = document
            .canonicals
            .iter()
            .find_map(|canonical| canonical.address.as_ref())
        else {
            return;
        };
        if canonical.host_str() != page.address.host_str() {
            self.add(
                &book::CANONICAL_OTHER_SITE,
                format!("It names {canonical}."),
            )
            .related = vec![canonical.clone()];
        } else if !same_page(canonical, &page.address) {
            self.add(&book::CANONICAL_ELSEWHERE, format!("It names {canonical}."))
                .related = vec![canonical.clone()];
        }
    }

    fn titles(&mut self, document: &Document) {
        let Some(title) = document.titles.iter().find(|title| !title.is_empty()) else {
            self.add(
                &book::TITLE_MISSING,
                "The page has no title, or an empty one.",
            );
            return;
        };
        if document.titles.len() > 1 {
            let evidence = format!("It has {} title elements.", document.titles.len());
            self.add(&book::TITLE_SEVERAL, evidence);
        }
        let length = characters(title);
        if length > LONGEST_TITLE {
            self.add(
                &book::TITLE_LONG,
                format!("The title has {length} characters: {}.", quote(title)),
            );
        } else if length < SHORTEST_TITLE {
            self.add(
                &book::TITLE_SHORT,
                format!("The title has {length} characters: {}.", quote(title)),
            );
        }
    }

    fn descriptions(&mut self, document: &Document) {
        let Some(description) = document.descriptions.iter().find(|text| !text.is_empty()) else {
            self.add(
                &book::DESCRIPTION_MISSING,
                "The page has no meta description, or an empty one.",
            );
            return;
        };
        if document.descriptions.len() > 1 {
            let evidence = format!("It has {} meta descriptions.", document.descriptions.len());
            self.add(&book::DESCRIPTION_SEVERAL, evidence);
        }
        let length = characters(description);
        if length > LONGEST_DESCRIPTION {
            self.add(
                &book::DESCRIPTION_LONG,
                format!("The description has {length} characters."),
            );
        } else if length < SHORTEST_DESCRIPTION {
            let evidence = format!(
                "The description has {length} characters: {}.",
                quote(description)
            );
            self.add(&book::DESCRIPTION_SHORT, evidence);
        }
    }

    fn headings(&mut self, document: &Document) {
        let main = document
            .headings
            .iter()
            .filter(|heading| heading.level == 1);
        match main.count() {
            0 => {
                self.add(&book::H1_MISSING, "The page has no h1 heading.");
            }
            1 => {}
            several => {
                self.add(&book::H1_SEVERAL, format!("It has {several} h1 headings."));
            }
        }
        let mut before = 0;
        for heading in &document.headings {
            if before > 0 && heading.level > before + 1 {
                let evidence = format!(
                    "An h{} follows an h{}: {}.",
                    heading.level,
                    before,
                    quote(&heading.text)
                );
                self.add(&book::HEADING_SKIPPED, evidence);
                break;
            }
            before = heading.level;
        }
        let empty = document
            .headings
            .iter()
            .filter(|heading| heading.text.is_empty());
        let empty = empty.count();
        if empty > 0 {
            self.add(
                &book::HEADING_EMPTY,
                format!("{} without text.", count(empty, "heading", "headings")),
            );
        }
    }

    fn content(&mut self, document: &Document) {
        let keeps_out = document.robots.iter().any(RobotsMark::keeps_out);
        if !keeps_out && document.text.words < FEWEST_WORDS {
            let evidence = format!(
                "The main text has {}.",
                count(document.text.words as usize, "word", "words")
            );
            self.add(&book::CONTENT_THIN, evidence);
        }
        if document.language.is_none() {
            self.add(
                &book::LANGUAGE_MISSING,
                "The html element has no lang attribute.",
            );
        }
        if !document.names_charset {
            self.add(
                &book::CHARSET_MISSING,
                "Neither the Content-Type header nor the page names a character set.",
            );
        }
    }

    fn links(&mut self, document: &Document) {
        let without_text: Vec<String> = document
            .links
            .iter()
            .filter(|link| link.anchor.is_empty())
            .map(|link| link.address.to_string())
            .collect();
        if !without_text.is_empty() {
            let evidence = named_list(&without_text, "link", "links", "without text");
            self.add(&book::LINK_WITHOUT_TEXT, evidence);
        }
        if !document.unreadable_links.is_empty() {
            let quoted: Vec<String> = document
                .unreadable_links
                .iter()
                .map(|text| quote(text))
                .collect();
            let evidence = named_list(
                &quoted,
                "link names",
                "links name",
                "an address that cannot be read",
            );
            self.add(&book::LINK_UNREADABLE, evidence);
        }
        let all = document.links.len();
        let is_cut = document.cut.iter().any(|name| name == "links");
        if all > MOST_LINKS || is_cut {
            let more = if is_cut { "more than " } else { "" };
            self.add(&book::LINKS_TOO_MANY, format!("It has {more}{all} links."));
        }
        let nofollow: Vec<String> = document
            .links
            .iter()
            .filter(|link| link.is_inside && link.nofollow)
            .map(|link| link.address.to_string())
            .collect();
        if !nofollow.is_empty() {
            let evidence = named_list(
                &nofollow,
                "link",
                "links",
                "within the site marked nofollow",
            );
            self.add(&book::LINKS_NOFOLLOW_INSIDE, evidence);
        }
        let page = &self.page.address;
        let inside = document
            .links
            .iter()
            .filter(|link| link.is_inside && !same_page(&link.address, page));
        if inside.count() == 0 {
            self.add(
                &book::DEAD_END,
                "None of its links leads to another page of the site.",
            );
        }
        if let Some(depth) = self.page.depth.filter(|depth| *depth > DEEPEST) {
            self.add(
                &book::PAGE_DEEP,
                format!("It is {depth} links away from the start."),
            );
        }
    }

    fn images(&mut self, document: &Document) {
        let described = |image: &&ever_pinler_audit_rule_api::Image| image.description.is_none();
        let without: Vec<String> = document
            .images
            .iter()
            .filter(described)
            .map(|image| {
                image
                    .address
                    .as_ref()
                    .map_or_else(String::new, ToString::to_string)
            })
            .collect();
        if !without.is_empty() {
            let evidence = named_list(&without, "image", "images", "without an alt attribute");
            self.add(&book::IMAGE_WITHOUT_DESCRIPTION, evidence);
        }
        let without_size = document
            .images
            .iter()
            .filter(|image| !image.has_size)
            .count();
        if without_size > 0 {
            let evidence = format!(
                "{} without width and height.",
                count(without_size, "image", "images")
            );
            self.add(&book::IMAGE_WITHOUT_SIZE, evidence);
        }
    }

    fn data(&mut self, document: &Document) {
        let broken = document
            .structured
            .iter()
            .filter_map(|data| data.error.as_deref());
        let broken: Vec<&str> = broken.collect();
        if let Some(first) = broken.first() {
            let blocks = count(broken.len(), "block", "blocks");
            self.add(
                &book::STRUCTURED_BROKEN,
                format!("{blocks} of JSON-LD cannot be read: {first}."),
            );
        }
        let named = |name: &str| {
            document
                .sharing
                .iter()
                .any(|named| named.name == name && !named.value.is_empty())
        };
        let missing: Vec<&str> = ["og:title", "og:description", "og:image"]
            .into_iter()
            .filter(|name| !named(name))
            .collect();
        if !missing.is_empty() {
            self.add(
                &book::SHARING_MISSING,
                format!("It lacks {}.", missing.join(", ")),
            );
        }
    }

    fn languages(&mut self, document: &Document) {
        if document.alternates.is_empty() {
            return;
        }
        let invalid = document
            .alternates
            .iter()
            .find(|alternate| !is_language(&alternate.language));
        if let Some(alternate) = invalid {
            let evidence = format!("It names the language {}.", quote(&alternate.language));
            self.add(&book::HREFLANG_INVALID, evidence);
        }
        let page = &self.page.address;
        let names_itself = document
            .alternates
            .iter()
            .filter_map(|alternate| alternate.address.as_ref())
            .any(|address| same_page(address, page));
        if !names_itself {
            let languages = document.alternates.len();
            let evidence = format!(
                "It names {}, none of them its own address.",
                count(languages, "language", "languages")
            );
            self.add(&book::HREFLANG_NO_SELF, evidence);
        }
    }

    fn experience(&mut self, document: &Document) {
        let page = &self.page.address;
        if page.scheme() == "http" {
            self.add(&book::NOT_SECURE, format!("It is served at {page}."));
        } else {
            let parts = document
                .parts
                .iter()
                .filter(|part| part.kind != PartKind::Form);
            let parts = parts.map(|part| &part.address);
            let images = document
                .images
                .iter()
                .filter_map(|image| image.address.as_ref());
            let plain: Vec<String> = parts
                .chain(images)
                .filter(|address| address.scheme() == "http")
                .map(ToString::to_string)
                .collect();
            if !plain.is_empty() {
                let evidence = named_list(&plain, "file is", "files are", "loaded over http");
                self.add(&book::MIXED_CONTENT, evidence);
            }
        }
        if document.viewport.is_none() {
            self.add(&book::VIEWPORT_MISSING, "The page has no meta viewport.");
        }
    }

    fn speed(&mut self) {
        let Some(answer) = &self.page.answer else {
            return;
        };
        if answer.first_byte_ms > SLOWEST_MS {
            self.add(
                &book::PAGE_SLOW,
                format!("The first byte came after {} ms.", answer.first_byte_ms),
            );
        }
        let is_html = self.page.outcome == Outcome::Read;
        if is_html && (answer.bytes > HEAVIEST || answer.is_cut) {
            let more = if answer.is_cut { "more than " } else { "" };
            let kilobytes = answer.bytes / 1024;
            self.add(
                &book::PAGE_HEAVY,
                format!("The HTML has {more}{kilobytes} kB."),
            );
        }
    }

    fn address(&mut self) {
        let asked = self.page.asked.as_str();
        let length = asked.chars().count();
        if length > LONGEST_ADDRESS {
            self.add(
                &book::ADDRESS_LONG,
                format!("The address has {length} characters."),
            );
        }
    }
}

fn mark_place(mark: &RobotsMark) -> &'static str {
    match mark.written_in {
        ever_pinler_audit_rule_api::WrittenIn::Header => "X-Robots-Tag header",
        ever_pinler_audit_rule_api::WrittenIn::Page => "meta robots tag",
    }
}

fn trouble_sentence(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::NameNotFound => "The name of the host does not exist.",
        Trouble::NotReached => "The server could not be reached.",
        Trouble::TooSlow => "The server did not answer in time.",
        Trouble::Certificate => "The certificate of the server is not valid for this name.",
        Trouble::NotAllowed => {
            "The address may not be read: it leads into a private network or to a port that is not of the web."
        }
        Trouble::Other => "The connection broke off.",
    }
}

/// Codes such as `en`, `de-AT`, `zh-Hant-TW` or `x-default`.
fn is_language(code: &str) -> bool {
    if code.eq_ignore_ascii_case("x-default") {
        return true;
    }
    let mut pieces = code.split('-');
    let first = pieces.next().unwrap_or_default();
    let is_letters = |piece: &str| piece.chars().all(|letter| letter.is_ascii_alphabetic());
    let first_fits = (2..=3).contains(&first.len()) && is_letters(first);
    first_fits
        && pieces.all(|piece| {
            (2..=8).contains(&piece.len()) && piece.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

/// "3 links without text: a, b, c." with at most a few named.
fn named_list(items: &[String], one: &str, many: &str, what: &str) -> String {
    let named: Vec<&str> = items.iter().take(NAMED).map(String::as_str).collect();
    let more = items.len().saturating_sub(NAMED);
    let tail = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    format!(
        "{} {what}: {}{tail}.",
        count(items.len(), one, many),
        named.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes_are_told_apart() {
        for good in ["en", "de-AT", "zh-Hant-TW", "x-default", "es-419"] {
            assert!(is_language(good), "{good}");
        }
        for bad in ["", "english", "e", "en_US", "de-"] {
            assert!(!is_language(bad), "{bad}");
        }
    }

    #[test]
    fn long_lists_are_counted() {
        let items: Vec<String> = (1..=7).map(|n| format!("/{n}")).collect();
        let said = named_list(&items, "link", "links", "without text");
        assert_eq!(said, "7 links without text: /1, /2, /3, /4, /5 and 2 more.");
    }
}
