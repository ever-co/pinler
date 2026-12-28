// SPDX-License-Identifier: Apache-2.0
//! The sources of an answer: which page each one is, whose it is, and which words of the answer it stands behind.
//!
//! Suppliers say the last part in four ways, and some do not say it at all. What is reported is only what the supplier
//! said: a source without a place in the answer stays a source of the list, and no place is guessed.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use ever_pinler_host_rules::belongs_to_site;
use ever_pinler_text_rules::characters::is_space;
use ever_pinler_text_rules::length::first_units;
use serde::Serialize;
use serde_json::Value;
use url::Url;

use crate::links::{host_of, safe_link};
use crate::markdown::{Linked, links, markers, plain_places};
use crate::places::Places;
use crate::shown::{is_unsafe, shown};
use crate::values::{list, object};

const LONGEST_ADDRESS: usize = 8192;
const LONGEST_TITLE: usize = 300;
const LONGEST_EXCERPT: usize = 1200;
pub(crate) const LONGEST_QUOTE: usize = 410;
const LONGEST_ANCHOR: usize = 160;
/// How much of the line around a source is quoted, in UTF-16 units before it and behind it.
const BEFORE: usize = 140;
const BEHIND: usize = 90;
/// How many passages of one source are quoted. All of them are counted.
const QUOTED: usize = 3;
const MOST_COMPARED: usize = 100;

/// The form field with the sites a workspace compares itself with.
#[must_use]
pub fn comparison_field() -> ever_pinler_plugin_api::settings::Field {
    let label = "Competing domains (comma-separated)";
    ever_pinler_plugin_api::settings::Field::text("comparisonDomains", label).says_optional()
}

/// A source as a supplier or a person gave it. Nothing in it was checked yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Citation {
    /// The address of the page.
    pub url: Option<String>,
    /// Its title.
    pub title: Option<String>,
    /// What it says.
    pub excerpt: Option<String>,
    /// Where the words it stands behind start in the answer, in UTF-16 units.
    pub start: Option<u64>,
    /// Where they end.
    pub end: Option<u64>,
}

impl Citation {
    /// A source of which only the address is known.
    #[must_use]
    pub fn of(url: impl Into<String>) -> Self {
        Self {
            url: Some(url.into()),
            ..Self::default()
        }
    }

    /// Reads a source given as its address or as an object. A member of another kind is left out.
    #[must_use]
    pub fn read(value: &Value) -> Self {
        if let Some(url) = value.as_str() {
            return Self::of(url);
        }
        let given = object(Some(value));
        let text = |name| given.get(name).and_then(Value::as_str).map(str::to_owned);
        Self {
            url: text("url"),
            title: text("title"),
            excerpt: text("excerpt"),
            start: whole(given.get("start")),
            end: whole(given.get("end")),
        }
    }
}

/// A whole number from 0 on, also when it is written with a fraction of zero.
pub(crate) fn whole(value: Option<&Value>) -> Option<u64> {
    crate::values::number(value)?.as_u64()
}

/// The address of a source, when a person can safely open it.
#[must_use]
pub fn citation_url(address: &str) -> Option<Url> {
    let is_sized = address.encode_utf16().count() <= LONGEST_ADDRESS;
    let is_plain = is_web(address) && is_sized && !address.contains(is_unsafe);
    is_plain
        .then(|| safe_link(Some(&Value::from(address))))
        .flatten()
}

fn is_web(address: &str) -> bool {
    let starts = |scheme: &str| {
        let start = address.get(..scheme.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    starts("http://") || starts("https://")
}

/// How a source came to its place in the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Attachment {
    /// The supplier gave the place.
    ProviderSpan,
    /// The supplier named the source under a block of the answer.
    ProviderBlock,
    /// The supplier wrote the number of the source into the answer.
    ProviderMarker,
    /// The answer links to the page.
    MarkdownLink,
    /// It is only in the list of sources.
    SourceList,
}

/// Words of an answer that a source stands behind.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Passage {
    /// Where they start in the answer, in UTF-16 units.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<usize>,
    /// Where they end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<usize>,
    /// The number of the source in the marker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_number: Option<u64>,
    /// The block of the supplier's answer, as a JSON pointer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_path: Option<String>,
    /// The id of the source under that block.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_index: Option<u64>,
    /// The words, on one line, with a little around them.
    pub quote: String,
}

/// The passages the supplier itself tied to one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    /// How.
    pub attachment: Attachment,
    /// How many there are.
    pub count: usize,
    /// The first of them.
    pub passages: Vec<Passage>,
}

/// The passages a supplier tied to its sources, by the place of the source in the list.
pub type SourcePassages = BTreeMap<usize, Attached>;

/// Adds one passage of a source.
pub(crate) fn attach(
    passages: &mut SourcePassages,
    source: usize,
    attachment: Attachment,
    passage: impl FnOnce() -> Passage,
) {
    let of_source = passages.entry(source).or_insert_with(|| Attached {
        attachment,
        count: 0,
        passages: Vec::new(),
    });
    of_source.count += 1;
    if of_source.passages.len() < QUOTED {
        of_source.passages.push(passage());
    }
}

/// The passages of an answer that names its sources by their number, `[[1]]` or `[[1, 2]]`, and whether a number names
/// no source. Only a supplier that defines this notation is read this way: elsewhere it is plain text.
#[must_use]
pub fn numbered_passages(answer: &str, sources: usize) -> (SourcePassages, bool) {
    let mut passages = SourcePassages::new();
    if !answer.contains("[[") {
        return (passages, false);
    }
    let Some(plain) = plain_places(answer) else {
        return (passages, true);
    };
    let places = Places::new(answer);
    let mut is_incomplete = false;
    for (place, numbers) in plain.iter().flat_map(|plain| markers(answer, plain)) {
        for number in numbers {
            let source = usize::try_from(number)
                .ok()
                .and_then(|number| number.checked_sub(1));
            let Some(source) = source.filter(|source| *source < sources) else {
                is_incomplete = true;
                continue;
            };
            attach(&mut passages, source, Attachment::ProviderMarker, || {
                Passage {
                    reference_number: Some(number),
                    ..passage(&places, &place, None)
                }
            });
        }
    }
    (passages, is_incomplete)
}

/// The words around a place, inside its line. `words` stands in for the text of a link.
fn passage(places: &Places<'_>, place: &Range<usize>, words: Option<&str>) -> Passage {
    let answer = places.text();
    let (start, end) = (places.units(place.start), places.units(place.end));
    let before = last_units(line_before(answer, place.start), BEFORE);
    let behind = answer.get(place.end..).unwrap_or_default();
    let line = behind.split('\n').next().unwrap_or_default();
    let anchor = words
        .or_else(|| answer.get(place.clone()))
        .unwrap_or_default();
    let is_cut = anchor.encode_utf16().count() > LONGEST_ANCHOR;
    let quote = [
        before,
        &shown(anchor, LONGEST_ANCHOR),
        if is_cut { "\u{2026}" } else { "" },
        first_units(line, BEHIND),
    ];
    Passage {
        start: Some(start),
        end: Some(end),
        quote: shown(&quote.concat(), LONGEST_QUOTE),
        ..Passage::default()
    }
}

/// The text from the start of the line to a place. A line end at the place itself belongs to the line before.
fn line_before(answer: &str, place: usize) -> &str {
    let before = answer.get(..place).unwrap_or_default();
    let start = before.rfind('\n').map_or(0, |end| end + 1);
    before.get(start..).unwrap_or_default()
}

/// The last characters that fit into so many UTF-16 units.
fn last_units(text: &str, most: usize) -> &str {
    let mut left = most;
    let fitting = text.char_indices().rev().take_while(|(_, character)| {
        let units = character.len_utf16();
        let fits = units <= left;
        left = if fits { left - units } else { 0 };
        fits
    });
    let start = fitting.last().map_or(text.len(), |(start, _)| start);
    text.get(start..).unwrap_or_default()
}

/// Whose page a source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Relationship {
    /// The project's own.
    Project,
    /// One of the sites it compares itself with.
    Competing,
    /// Nobody's that is known.
    Unclassified,
}

/// A source a person can open, with what the answer does with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Its address.
    pub url: Url,
    /// Its title, or its host.
    pub title: String,
    /// What it says. Empty when the supplier did not tell.
    pub excerpt: String,
    /// Whose it is.
    pub relationship: Relationship,
    /// The site it belongs to: the project's or a compared one.
    pub matched_domain: Option<String>,
    /// How its passages were found.
    pub attachment: Attachment,
    /// The first passages.
    pub passages: Vec<Passage>,
    /// How many passages there are.
    pub passage_count: usize,
    /// Where the supplier placed it in the answer, in UTF-16 units.
    pub span: Option<Range<usize>>,
}

/// Explains the sources of an answer. `project` is the host of the project, empty when there is none; `comparison` holds the sites it compares
/// itself with, as a list or as a text with commas or spaces between them. One without a safe address is left out.
#[must_use]
pub fn explain_citations(
    answer: &str,
    project: &str,
    comparison: Option<&Value>,
    citations: &[Citation],
    attached: &SourcePassages,
) -> Vec<Source> {
    if citations.is_empty() {
        return Vec::new();
    }
    let reading = Reading {
        places: Places::new(answer),
        links: links(answer),
        project,
        peers: compared_hosts(comparison),
    };
    let numbered = citations.iter().enumerate();
    let sources = numbered.filter_map(|(number, one)| reading.source(one, attached.get(&number)));
    sources.collect()
}

/// An answer and what its sources are held against.
struct Reading<'a> {
    places: Places<'a>,
    links: BTreeMap<Url, Vec<Linked>>,
    project: &'a str,
    peers: Vec<String>,
}

impl Reading<'_> {
    fn source(&self, citation: &Citation, attached: Option<&Attached>) -> Option<Source> {
        let url = citation_url(citation.url.as_deref()?)?;
        let host = host_of(&url).to_owned();
        let (relationship, matched_domain) = self.relationship(&host);
        let span = self.span(citation);
        let linked = self.links.get(&url).map_or_default(Vec::as_slice);
        let attached = attached.filter(|_| span.is_none());
        let attachment = match (&span, attached) {
            (Some(_), _) => Attachment::ProviderSpan,
            (None, Some(attached)) => attached.attachment,
            (None, None) if linked.is_empty() => Attachment::SourceList,
            (None, None) => Attachment::MarkdownLink,
        };
        let (passages, passage_count) = match (&span, attached) {
            (Some(span), _) => (vec![self.at(span, linked)], 1),
            (None, Some(attached)) => (whole_quotes(&attached.passages), attached.count),
            (None, None) => (self.of_links(linked), linked.len()),
        };
        let title = shown(citation.title.as_deref().unwrap_or_default(), LONGEST_TITLE);
        Some(Source {
            title: if title.is_empty() { host } else { title },
            excerpt: shown(
                citation.excerpt.as_deref().unwrap_or_default(),
                LONGEST_EXCERPT,
            ),
            relationship,
            matched_domain,
            attachment,
            passages,
            passage_count,
            span: span.map(|span| self.places.units(span.start)..self.places.units(span.end)),
            url,
        })
    }

    fn relationship(&self, host: &str) -> (Relationship, Option<String>) {
        let project = self.project.strip_suffix('.').unwrap_or(self.project);
        if !project.is_empty() && belongs_to_site(host, project) {
            return (Relationship::Project, Some(self.project.to_owned()));
        }
        let mut peers = self.peers.iter();
        match peers.find(|peer| belongs_to_site(host, peer)) {
            Some(peer) => (Relationship::Competing, Some(peer.clone())),
            None => (Relationship::Unclassified, None),
        }
    }

    /// The place the supplier gave, when the answer has words there.
    fn span(&self, citation: &Citation) -> Option<Range<usize>> {
        let byte = |units: Option<u64>| self.places.byte(usize::try_from(units?).ok()?);
        self.places.span(byte(citation.start), byte(citation.end))
    }

    /// The passage of a place the supplier gave. When that is exactly a link, its words are quoted without the address.
    fn at(&self, span: &Range<usize>, linked: &[Linked]) -> Passage {
        let link = linked.iter().find(|link| link.place == *span);
        passage(&self.places, span, link.map(|link| link.words.as_str()))
    }

    fn of_links(&self, linked: &[Linked]) -> Vec<Passage> {
        let quoted = linked.iter().take(QUOTED);
        let passages = quoted.map(|link| passage(&self.places, &link.place, Some(&link.words)));
        passages.collect()
    }
}

fn whole_quotes(passages: &[Passage]) -> Vec<Passage> {
    let passages = passages.iter().cloned().map(|passage| Passage {
        quote: shown(&passage.quote, LONGEST_QUOTE),
        ..passage
    });
    passages.collect()
}

/// The hosts of the sites a project compares itself with, the longest first, so `shop.example.com` is found before
/// `example.com`.
fn compared_hosts(comparison: Option<&Value>) -> Vec<String> {
    let texts: Vec<&str> = match comparison {
        Some(Value::String(text)) => text
            .split(|sign: char| sign == ',' || is_space(sign))
            .collect(),
        other => list(other)
            .unwrap_or_default()
            .iter()
            .take(MOST_COMPARED)
            .filter_map(Value::as_str)
            .collect(),
    };
    let mut known = BTreeSet::new();
    let hosts = texts
        .into_iter()
        .filter(|text| !text.is_empty())
        .take(MOST_COMPARED);
    let hosts = hosts.filter_map(compared_host);
    let mut hosts: Vec<String> = hosts.filter(|host| known.insert(host.clone())).collect();
    hosts.sort_by_key(|host| std::cmp::Reverse(host.len()));
    hosts
}

/// The host of a site given as its address or as its bare name.
fn compared_host(text: &str) -> Option<String> {
    let url = if is_web(text) {
        citation_url(text)
    } else if text.contains(['/', '?', '#', '@', ':']) {
        None
    } else {
        citation_url(&format!("https://{text}"))
    };
    Some(host_of(&url?).to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_person_names_the_sites_to_compare_with_in_a_field_that_may_stay_empty() {
        let field = comparison_field();
        assert_eq!(field.name, "comparisonDomains");
        assert_eq!(field.label, "Competing domains (comma-separated)");
        assert!(!field.required);
    }

    #[test]
    fn an_address_with_a_hidden_sign_or_of_an_endless_length_is_no_source() {
        assert!(citation_url("https://example.com/a").is_some());
        let long = format!("https://example.com/{}", "a".repeat(LONGEST_ADDRESS));
        for refused in [
            "https://example.com/\u{202e}a",
            "https://example.com/\na",
            "//example.com/a",
            "mailto:somebody@example.com",
            &long,
        ] {
            assert_eq!(citation_url(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn the_first_hundred_sites_count_and_the_longest_name_comes_first() {
        let sites: Vec<String> = (0..120)
            .map(|number| format!("site-{number}.example"))
            .collect();
        assert_eq!(compared_hosts(Some(&json!(sites))).len(), 100);
        assert_eq!(compared_hosts(Some(&json!(sites.join(", ")))).len(), 100);
        let nested = json!("example.com shop.example.com. EXAMPLE.com a/b name@example.com");
        assert_eq!(
            compared_hosts(Some(&nested)),
            ["shop.example.com", "example.com"]
        );
    }

    #[test]
    fn a_source_is_read_from_an_address_or_an_object() {
        let whole = json!({ "url": "https://example.com/", "title": 7, "excerpt": "a", "start": 1.0, "end": -1 });
        let read = Citation::read(&whole);
        assert_eq!((read.title, read.start, read.end), (None, Some(1), None));
        assert_eq!(
            Citation::read(&json!("https://example.com/")),
            Citation::of("https://example.com/")
        );
        assert_eq!(Citation::read(&json!(7)), Citation::default());
    }
}
