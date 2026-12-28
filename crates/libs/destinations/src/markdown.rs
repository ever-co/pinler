// SPDX-License-Identifier: Apache-2.0
//! Reading a Markdown list: its sections, where a new line goes, and the lines that carry a product already.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use ever_pinler_destination_api::{Duplicate, Ordering as ListOrdering, Section};
use ever_pinler_text_rules::length::utf16_units;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::collation::compare_letters;
use ever_pinler_text_rules::characters;

#[expect(clippy::expect_used, reason = "patterns written in the code")]
static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(#{1,6})\s+(.*?)\s*#*\s*$").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*)([-*+])\s+(.*)$").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static FENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(`{3,}|~{3,})(.*)$").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static LINK_TEXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static NOT_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static ITEM_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:\*\*)?\[([^\]]+)\]").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static LABEL_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s[-\u{2013}\u{2014}:]\s").expect("a pattern"));

/// Where a new line went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Insertion {
    /// The whole file with the new line.
    pub content: String,
    /// The number of the new line, from 1.
    pub line: u32,
    /// The new line.
    pub text: String,
    /// The line before it.
    pub before: Option<String>,
    /// The line after it.
    pub after: Option<String>,
    /// The heading of its section as the file writes it.
    pub section: Option<String>,
}

/// Where and how a new line goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placing<'a> {
    /// The section, or nothing for the whole file.
    pub section: Option<&'a str>,
    /// Alphabetical or at the end.
    pub ordering: ListOrdering,
    /// What the line is sorted by: the name of the product.
    pub sort_key: &'a str,
}

/// Why no line can go in.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NoPlace(pub String);

struct Item {
    index: usize,
    end: usize,
    indent: String,
    bullet: String,
    key: String,
}

struct Heading {
    index: usize,
    level: usize,
    text: String,
}

/// The lines of a file, each with its own ending.
struct Lines {
    texts: Vec<String>,
    endings: Vec<&'static str>,
}

impl Lines {
    fn of(markdown: &str) -> Self {
        let mut texts = Vec::new();
        let mut endings = Vec::new();
        let mut rest = markdown;
        loop {
            let Some(at) = rest.find('\n') else {
                texts.push(rest.to_owned());
                endings.push("");
                break;
            };
            let line = &rest[..at];
            if let Some(bare) = line.strip_suffix('\r') {
                texts.push(bare.to_owned());
                endings.push("\r\n");
            } else {
                texts.push(line.to_owned());
                endings.push("\n");
            }
            rest = &rest[at + 1..];
        }
        Self { texts, endings }
    }

    /// The ending of the first line that has one, for a line that needs one where none stood.
    fn first_ending(&self) -> &'static str {
        let found = self.endings.iter().find(|ending| !ending.is_empty());
        found.copied().unwrap_or("\n")
    }

    /// Puts a line before the line `at`, with the ending of the line before it.
    fn insert(&mut self, at: usize, text: String) {
        let first = self.first_ending();
        let previous = at.checked_sub(1).map(|one| self.endings[one]);
        let ending = match previous {
            Some("") => {
                self.endings[at - 1] = first;
                ""
            }
            Some(ending) => ending,
            None => first,
        };
        self.texts.insert(at, text);
        self.endings.insert(at, ending);
    }

    fn joined(&self) -> String {
        let mut joined = String::new();
        for (text, ending) in self.texts.iter().zip(&self.endings) {
            joined.push_str(text);
            joined.push_str(ending);
        }
        joined
    }
}

/// A heading as people would type it: link texts kept, case and signs left out.
#[must_use]
pub fn normalize_heading(value: &str) -> String {
    let link_text = LINK_TEXT.replace_all(value, "$1");
    let lower = link_text.to_lowercase();
    characters::trim(&NOT_WORD.replace_all(&lower, " ")).to_owned()
}

fn item_key(content: &str) -> String {
    let linked = ITEM_LINK.captures(content).and_then(|found| found.get(1));
    let label = linked.map_or_else(
        || {
            let end = LABEL_END
                .find(content)
                .map_or(content.len(), |one| one.start());
            content[..end].to_owned()
        },
        |link| link.as_str().to_owned(),
    );
    let plain: String = label
        .chars()
        .filter(|one| !matches!(one, '*' | '_' | '`'))
        .collect();
    characters::trim(&plain).to_lowercase()
}

struct Fence {
    marker: char,
    length: usize,
}

/// A fence closes only with the same character, at least as many of them, and nothing after.
fn next_fence(open: Option<Fence>, line: &str) -> Option<Fence> {
    let Some(found) = FENCE.captures(line) else {
        return open;
    };
    let run = found.get(1).map_or("", |one| one.as_str());
    let after = found.get(2).map_or("", |one| one.as_str());
    let marker = run.chars().next().unwrap_or('`');
    let length = run.chars().count();
    let Some(open) = open else {
        return Some(Fence { marker, length });
    };
    let closes =
        marker == open.marker && length >= open.length && characters::trim(after).is_empty();
    if closes {
        return None;
    }
    Some(open)
}

/// Lines inside a fenced code block, the fences included.
fn code_lines(lines: &[String], from: usize, to: usize) -> BTreeSet<usize> {
    let mut code = BTreeSet::new();
    let mut fence: Option<Fence> = None;
    for (index, line) in lines.iter().enumerate().take(to).skip(from) {
        let in_code = fence.is_some();
        fence = next_fence(fence, line);
        if in_code || fence.is_some() {
            code.insert(index);
        }
    }
    code
}

fn headings(lines: &[String]) -> Vec<Heading> {
    let code = code_lines(lines, 0, lines.len());
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if code.contains(&index) {
            continue;
        }
        let Some(heading) = HEADING.captures(line) else {
            continue;
        };
        let level = heading.get(1).map_or(0, |one| one.as_str().len());
        let text = heading.get(2).map_or("", |one| one.as_str()).to_owned();
        found.push(Heading { index, level, text });
    }
    found
}

fn region_end(lines: &[String], headings: &[Heading], start: usize) -> usize {
    let next = headings.iter().find(|heading| heading.index > start);
    next.map_or(lines.len(), |heading| heading.index)
}

/// The width of the white space before a line, counted as the old language counts length.
fn indent_of(line: &str) -> usize {
    utf16_units(line) - utf16_units(line.trim_start_matches(characters::is_space))
}

struct ItemLine {
    indent: String,
    bullet: String,
    content: String,
}

fn item_at(lines: &[String], code: &BTreeSet<usize>, index: usize) -> Option<ItemLine> {
    if code.contains(&index) {
        return None;
    }
    let found = ITEM.captures(&lines[index])?;
    Some(ItemLine {
        indent: found.get(1)?.as_str().to_owned(),
        bullet: found.get(2)?.as_str().to_owned(),
        content: found.get(3)?.as_str().to_owned(),
    })
}

/// Top-level items of one region. A nested line, a wrapped continuation or an indented paragraph after a blank line
/// belongs to the item above it.
fn items(lines: &[String], from: usize, to: usize) -> Vec<Item> {
    let code = code_lines(lines, from, to);
    let indents = (from..to).filter_map(|index| item_at(lines, &code, index));
    let Some(minimum) = indents.map(|item| utf16_units(&item.indent)).min() else {
        return Vec::new();
    };
    let mut found: Vec<Item> = Vec::new();
    let mut open = false;
    for (index, line) in lines.iter().enumerate().take(to).skip(from) {
        let item = item_at(lines, &code, index);
        if let Some(item) = item.filter(|item| utf16_units(&item.indent) == minimum) {
            found.push(Item {
                index,
                end: index,
                key: item_key(&item.content),
                indent: item.indent,
                bullet: item.bullet,
            });
            open = true;
            continue;
        }
        let Some(last) = found.last_mut() else {
            continue;
        };
        if !open || characters::trim(line).is_empty() {
            continue;
        }
        let adjacent = last.end + 1 == index;
        let indented = indent_of(line) > minimum;
        let continues = !HEADING.is_match(line) && (adjacent || indented);
        if continues {
            last.end = index;
        } else {
            open = false;
        }
    }
    found
}

/// The sections of a list that hold entries.
#[must_use]
pub fn list_sections(markdown: &str) -> Vec<Section> {
    let lines = Lines::of(markdown).texts;
    let all = headings(&lines);
    let sections = all.iter().map(|heading| {
        let end = region_end(&lines, &all, heading.index);
        let count = items(&lines, heading.index + 1, end).len();
        Section {
            heading: heading.text.clone(),
            level: u32::try_from(heading.level).unwrap_or_default(),
            line: u32::try_from(heading.index + 1).unwrap_or(u32::MAX),
            items: u32::try_from(count).unwrap_or(u32::MAX),
        }
    });
    sections.filter(|section| section.items > 0).collect()
}

/// Puts one new line into a list, next to the entries of its section. Every other line keeps its text and its ending.
///
/// # Errors
///
/// When the list has no such section, or the section holds no entry to stand next to.
pub fn insert_entry(
    markdown: &str,
    entry: &str,
    placing: &Placing<'_>,
) -> Result<Insertion, NoPlace> {
    let mut lines = Lines::of(markdown);
    let all = headings(&lines.texts);
    let mut from = 0;
    let mut to = lines.texts.len();
    let mut section: Option<&Heading> = None;
    if let Some(wanted) = placing.section {
        let normalized = normalize_heading(wanted);
        let found = all
            .iter()
            .find(|heading| normalize_heading(&heading.text) == normalized);
        let Some(found) = found else {
            return Err(NoPlace(format!(
                "The list has no section named \"{wanted}\"."
            )));
        };
        from = found.index + 1;
        to = region_end(&lines.texts, &all, found.index);
        section = Some(found);
    }
    let existing = items(&lines.texts, from, to);
    // One new line next to existing entries keeps the list intact. An empty section would need blank lines around it.
    let (Some(reference), Some(last)) = (existing.first(), existing.last()) else {
        let place = section.map_or_else(
            || "The list".to_owned(),
            |heading| format!("The section \"{}\"", heading.text),
        );
        return Err(NoPlace(format!(
            "{place} has no entries yet. Choose a section that already lists products."
        )));
    };
    let text = format!("{}{} {entry}", reference.indent, reference.bullet);
    let key = placing.sort_key.to_lowercase();
    let later = match placing.ordering {
        ListOrdering::Alphabetical => existing
            .iter()
            .find(|item| compare_letters(&item.key, &key) == Ordering::Greater),
        ListOrdering::Append => None,
    };
    let at = later.map_or(last.end + 1, |item| item.index);
    let before = at.checked_sub(1).map(|one| lines.texts[one].clone());
    let after = lines.texts.get(at).cloned();
    lines.insert(at, text.clone());
    Ok(Insertion {
        content: lines.joined(),
        line: u32::try_from(at + 1).unwrap_or(u32::MAX),
        text,
        before,
        after,
        section: section.map(|heading| heading.text.clone()),
    })
}

fn normalized_url(value: &str) -> String {
    let lower = characters::trim(value).to_lowercase();
    let bare = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);
    let bare = bare.strip_prefix("www.").unwrap_or(bare);
    let bare = bare.strip_suffix(".git").unwrap_or(bare);
    bare.trim_end_matches('/').to_owned()
}

fn is_word_sign(character: char) -> bool {
    character.is_ascii_lowercase()
        || character.is_ascii_digit()
        || character == '_'
        || character == '-'
}

/// The address stands alone at this place: no letter of a longer name before it, and after it the end of the line, a
/// sign that ends an address, a full stop that ends a sentence, or `.git`.
fn stands_alone(line: &str, start: usize, end: usize) -> bool {
    let before = line[..start].chars().next_back();
    let free_before = match before {
        None => true,
        Some('.') => line[..start].ends_with("www."),
        Some(one) => !is_word_sign(one),
    };
    if !free_before {
        return false;
    }
    let rest = &line[end..];
    let mut after = rest.chars();
    match after.next() {
        None => true,
        Some('.') => {
            let next = after.next();
            let ends_sentence =
                next.is_none_or(|one| !(one.is_ascii_lowercase() || one.is_ascii_digit()));
            ends_sentence || rest.starts_with(".git")
        }
        Some(one) => !is_word_sign(one),
    }
}

fn carries(line: &str, needle: &str) -> bool {
    let places = line.match_indices(needle);
    places
        .into_iter()
        .any(|(start, found)| stands_alone(line, start, start + found.len()))
}

/// What a list is searched for: the name and the addresses of the product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Product<'a> {
    /// The name.
    pub name: &'a str,
    /// The repository.
    pub repository_url: Option<&'a str>,
    /// The website.
    pub website_url: Option<&'a str>,
}

/// Lines that already carry the product, by its repository, its website or its exact name as a link text. An address
/// counts at any place of a line, only where it stands alone.
#[must_use]
pub fn find_existing(markdown: &str, product: &Product<'_>) -> Vec<Duplicate> {
    let addresses = [product.repository_url, product.website_url];
    let needles: Vec<String> = addresses
        .into_iter()
        .flatten()
        .filter(|one| !one.is_empty())
        .map(normalized_url)
        .filter(|one| one.contains('/') || one.contains('.'))
        .collect();
    let name = format!("[{}]", characters::trim(product.name).to_lowercase());
    let lines = Lines::of(markdown).texts;
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let lower = line.to_lowercase();
        let by_address = needles.iter().any(|needle| carries(&lower, needle));
        let by_name = lower.contains(&name);
        if by_address || by_name {
            let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            found.push(Duplicate {
                line: number,
                text: line.clone(),
            });
        }
    }
    found
}
