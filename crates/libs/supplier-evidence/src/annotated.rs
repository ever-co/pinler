// SPDX-License-Identifier: Apache-2.0
//! An answer that comes in blocks, each with notes on its own text: from here to there it stands on this page.

use std::collections::BTreeMap;
use std::ops::Range;

use ever_pinler_article_output::TreeWork;
use serde_json::{Map, Value};
use url::Url;

use crate::citations::{Citation, citation_url, whole};
use crate::markdown::{Linked, links_within};
use crate::places::Places;
use crate::values::{is_set, list, object, text};

/// How a supplier counts the places in its notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    /// In characters, and a place is a whole Markdown link. Only a note that fits such a link to its page is believed.
    Characters,
    /// In a unit it does not name. A text whose characters all count one is no riddle; in any other the note must also
    /// hold the words of its place.
    Unnamed,
}

/// One block of an answer.
#[derive(Debug, Clone, Copy)]
pub struct Block<'a> {
    /// Its text.
    pub text: &'a str,
    /// Its notes, when it has any.
    pub notes: Option<&'a Value>,
}

/// An answer in one piece.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Joined {
    /// The text.
    pub answer: String,
    /// Its sources with their places in the whole text, or nothing when no block had a list of them.
    pub citations: Option<Vec<Citation>>,
    /// Whether some blocks had a list and others with a text had none.
    pub is_incomplete: bool,
}

/// Joins the blocks of an answer with `separator` between them. A place counts from the start of its own block, so it
/// is moved to the whole text. A place that is not certain is dropped, and its source stays.
#[must_use]
pub fn join_annotated(blocks: &[Block<'_>], separator: &str, counted: Counted) -> Joined {
    let mut joined = Joined::default();
    let mut units = 0;
    let mut citations = Vec::new();
    let work = TreeWork::default();
    let (mut any_list, mut any_gap) = (false, false);
    for block in blocks {
        if !joined.answer.is_empty() && !block.text.is_empty() {
            joined.answer.push_str(separator);
            units += separator.encode_utf16().count();
        }
        let base = units;
        joined.answer.push_str(block.text);
        units += block.text.encode_utf16().count();
        let Some(notes) = list(block.notes) else {
            any_gap |= !block.text.is_empty();
            continue;
        };
        any_list = true;
        let reading = Reading::new(block.text, counted, &work);
        let of_block = notes.iter().filter_map(|note| reading.citation(note, base));
        citations.extend(of_block);
    }
    joined.citations = any_list.then_some(citations);
    joined.is_incomplete = any_list && any_gap;
    joined
}

struct Reading<'a> {
    places: Places<'a>,
    counted: Counted,
    /// The links of the block, where a place has to be one.
    links: BTreeMap<Url, Vec<Linked>>,
    /// Whether a character counts two in one unit and one in another.
    has_pairs: bool,
}

impl<'a> Reading<'a> {
    fn new(text: &'a str, counted: Counted, work: &TreeWork) -> Self {
        let links = match counted {
            Counted::Characters => links_within(text, work),
            Counted::Unnamed => BTreeMap::new(),
        };
        Self {
            places: Places::new(text),
            counted,
            links,
            has_pairs: text.chars().any(|one| one.len_utf16() == 2),
        }
    }

    fn citation(&self, note: &Value, base: usize) -> Option<Citation> {
        let note = object(Some(note));
        let kind = note.get("type");
        let is_other = is_set(kind) && text(kind) != "url_citation";
        if self.counted == Counted::Characters && is_other {
            return None;
        }
        let member = |name| note.get(name).and_then(Value::as_str).map(str::to_owned);
        let span = self.place(note).map(|place| {
            let start = base + self.places.units(place.start);
            start as u64..(base + self.places.units(place.end)) as u64
        });
        Some(Citation {
            url: member("url"),
            title: member("title"),
            excerpt: member("text"),
            start: span.as_ref().map(|span| span.start),
            end: span.as_ref().map(|span| span.end),
        })
    }

    /// The certain place of a note, in bytes of the block.
    fn place(&self, note: &Map<String, Value>) -> Option<Range<usize>> {
        let byte = |name| {
            let place = usize::try_from(whole(note.get(name))?).ok()?;
            match self.counted {
                Counted::Characters => self.places.byte_of_character(place),
                Counted::Unnamed => self.places.byte(place),
            }
        };
        let span = self.places.span(byte("start_index"), byte("end_index"))?;
        let is_certain = match self.counted {
            Counted::Characters => {
                let url = citation_url(text(note.get("url")))?;
                self.links.get(&url)?.iter().any(|link| link.place == span)
            }
            Counted::Unnamed => {
                let said = self.places.text().get(span.clone());
                !self.has_pairs || said == note.get("text").and_then(Value::as_str)
            }
        };
        is_certain.then_some(span)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn cited(joined: &Joined) -> Vec<Option<String>> {
        let units: Vec<u16> = joined.answer.encode_utf16().collect();
        let citations = joined.citations.iter().flatten();
        let words = citations.map(|one| {
            let start = usize::try_from(one.start?).ok()?;
            let end = usize::try_from(one.end?).ok()?;
            String::from_utf16(units.get(start..end)?).ok()
        });
        words.collect()
    }

    #[test]
    fn a_place_counted_in_characters_moves_with_its_block() {
        let prefix = "\u{1f9ed} Measured evidence.";
        let link = "[[1]](https://source.test/guide)";
        let written = format!("{prefix}{link}");
        let (start, end) = (prefix.chars().count(), written.chars().count());
        let notes = json!([
            { "type": "url_citation", "url": "https://source.test/guide", "start_index": start, "end_index": end },
            { "type": "url_citation", "url": "https://unlinked.test/", "start_index": -33, "end_index": 4 },
            { "type": "file_citation", "url": "https://file.test/" },
        ]);
        let none = json!([]);
        let blocks = [
            Block {
                text: "Earlier block with a different topic.",
                notes: Some(&none),
            },
            Block {
                text: &written,
                notes: Some(&notes),
            },
            Block {
                text: "Partial coverage without a source field.",
                notes: None,
            },
        ];
        let joined = join_annotated(&blocks, "\n", Counted::Characters);
        assert_eq!(cited(&joined), [Some(link.to_owned()), None]);
        assert!(joined.is_incomplete);
    }

    #[test]
    fn all_blocks_together_take_the_time_of_one_answer() {
        let heavy = "*[".repeat(100_000);
        let link = "[a](https://source.test/guide)";
        let notes = json!([{ "url": "https://source.test/guide", "start_index": 0, "end_index": link.len() }]);
        let block = |text| Block {
            text,
            notes: Some(&notes),
        };
        let light = join_annotated(&[block(link)], "\n", Counted::Characters);
        assert_eq!(cited(&light), [Some(link.to_owned())]);
        let joined = join_annotated(&[block(&heavy), block(link)], "\n", Counted::Characters);
        assert_eq!(cited(&joined), [None, None]);
    }

    #[test]
    fn a_place_in_an_unnamed_unit_is_believed_where_every_unit_agrees() {
        let notes = json!([
            { "url": "https://docs.example.org/guide", "start_index": 9, "end_index": 16, "text": "passage" },
            { "url": "https://other.test/", "start_index": 50, "end_index": 55 },
            { "url": "javascript:void(0)" },
        ]);
        let none = json!([]);
        let blocks = [
            Block {
                text: "Initial context.",
                notes: Some(&none),
            },
            Block {
                text: "Measured passage from the next block.",
                notes: Some(&notes),
            },
        ];
        let joined = join_annotated(&blocks, "\n\n", Counted::Unnamed);
        assert_eq!(cited(&joined), [Some("passage".to_owned()), None, None]);
        assert!(!joined.is_incomplete);
    }

    #[test]
    fn in_a_text_with_characters_of_two_units_a_note_must_hold_its_words() {
        let with_words =
            json!([{ "url": "https://a.test/", "start_index": 3, "end_index": 7, "text": "here" }]);
        let without = json!([{ "url": "https://a.test/", "start_index": 3, "end_index": 7 }]);
        let of = |notes| {
            [Block {
                text: "\u{1f9ed} here",
                notes: Some(notes),
            }]
        };
        let words = |notes| cited(&join_annotated(&of(notes), "\n\n", Counted::Unnamed));
        assert_eq!(words(&with_words), [Some("here".to_owned())]);
        assert_eq!(words(&without), [None]);
    }

    #[test]
    fn blocks_without_any_list_have_no_sources() {
        let blocks = [
            Block {
                text: "One.",
                notes: None,
            },
            Block {
                text: "",
                notes: None,
            },
        ];
        let joined = join_annotated(&blocks, "\n", Counted::Characters);
        assert_eq!(
            (
                joined.answer.as_str(),
                joined.citations,
                joined.is_incomplete
            ),
            ("One.", None, false)
        );
    }
}
