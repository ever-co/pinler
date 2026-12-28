// SPDX-License-Identifier: Apache-2.0
//! The answer a search engine shows above its results, as two suppliers send it: a tree of blocks, each with the ids of
//! the sources it stands on, and the list of those sources.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::citations::{
    Attachment, Citation, LONGEST_QUOTE, Passage, SourcePassages, attach, citation_url, whole,
};
use crate::links::is_search_redirect;
use crate::shown::shown;
use crate::values::{list, object, text};

/// How deep blocks may stand in each other.
const DEEPEST: usize = 32;

/// The names a supplier has for the parts of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockNames {
    /// The member with the words.
    pub words: &'static str,
    /// The member with the blocks inside.
    pub inside: &'static str,
}

/// An answer read from its blocks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Surface {
    /// All its words, a line for each part.
    pub text: String,
    /// Its sources, or nothing when the supplier sent no list. A source behind a redirect of the search engine has no
    /// address yet.
    pub citations: Option<Vec<Citation>>,
    /// The blocks that stand on each source.
    pub passages: SourcePassages,
    /// The place in the list of each source by its id, or nothing for an id that two sources have.
    pub places: BTreeMap<u64, Option<usize>>,
    /// Whether something could not be read: an id without a source, or blocks too deep in each other.
    pub is_incomplete: bool,
}

/// Reads the blocks and the sources of an answer. `path` is where the blocks stand in the supplier's answer, as a JSON
/// pointer, and is told with every passage.
#[must_use]
pub fn read_surface(
    names: BlockNames,
    blocks: Option<&Value>,
    references: Option<&Value>,
    path: &str,
) -> Surface {
    let mut surface = Surface::default();
    if let Some(references) = list(references) {
        surface.citations = Some(references.iter().map(source).collect());
        for (place, reference) in references.iter().enumerate() {
            let id = whole(object(Some(reference)).get("index"));
            let Some(id) = id else { continue };
            let known = surface.places.entry(id);
            known
                .and_modify(|known| *known = None)
                .or_insert(Some(place));
        }
    }
    surface.text = surface.read(names, list(blocks).unwrap_or_default(), path, 0);
    surface
}

fn source(reference: &Value) -> Citation {
    let reference = object(Some(reference));
    let member = |name| {
        reference
            .get(name)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let url = citation_url(text(reference.get("link")));
    Citation {
        url: url.filter(|url| !is_search_redirect(url)).map(String::from),
        title: member("title"),
        excerpt: member("snippet"),
        ..Citation::default()
    }
}

impl Surface {
    fn read(&mut self, names: BlockNames, blocks: &[Value], path: &str, depth: usize) -> String {
        if blocks.is_empty() {
            return String::new();
        }
        if depth >= DEEPEST {
            self.is_incomplete = true;
            return String::new();
        }
        let mut parts = Vec::new();
        for (number, block) in blocks.iter().enumerate() {
            let block = object(Some(block));
            let path = format!("{path}/{number}");
            let inside = list(block.get(names.inside)).unwrap_or_default();
            let inside_path = format!("{path}/{}", names.inside);
            let inside = self.read(names, inside, &inside_path, depth + 1);
            let mut lines = vec![
                text(block.get(names.words)).to_owned(),
                text(block.get("code")).to_owned(),
            ];
            lines.extend(rows_of_table(block.get("table")));
            lines.push(inside);
            let words = joined(lines, "\n");
            self.attach(block.get("reference_indexes"), &words, &path);
            parts.push(words);
        }
        joined(parts, "\n")
    }

    /// Ties the words of a block to the sources it names, each once.
    fn attach(&mut self, ids: Option<&Value>, words: &str, path: &str) {
        let mut seen = BTreeSet::new();
        for id in list(ids).unwrap_or_default() {
            let known = whole(Some(id)).and_then(|id| Some((id, *self.places.get(&id)?)));
            let Some((id, place)) = known else {
                self.is_incomplete = true;
                continue;
            };
            // An id that two sources have says nothing about which of them is meant.
            let Some(place) = place.filter(|_| !is_blank(words)) else {
                continue;
            };
            if !seen.insert(id) {
                continue;
            }
            // A little more than what is shown in the end, so the last cut falls where it would in the whole text.
            let quote = || shown(words, LONGEST_QUOTE + 2);
            attach(&mut self.passages, place, Attachment::ProviderBlock, || {
                Passage {
                    block_path: Some(path.to_owned()),
                    reference_index: Some(id),
                    quote: quote(),
                    ..Passage::default()
                }
            });
        }
    }
}

fn is_blank(words: &str) -> bool {
    ever_pinler_text_rules::characters::trim(words).is_empty()
}

/// The head and the rows of a table, each on a line.
fn rows_of_table(table: Option<&Value>) -> Vec<String> {
    let table = object(table);
    let rows = list(table.get("rows")).unwrap_or_default();
    let rows = table.get("headers").into_iter().chain(rows);
    let rows = rows.filter_map(Value::as_array).map(|cells| {
        let cells = cells.iter().map(|cell| text(Some(cell)).to_owned());
        joined(cells, " | ")
    });
    rows.collect()
}

/// The parts that say something, with `separator` between them.
fn joined(parts: impl IntoIterator<Item = String>, separator: &str) -> String {
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(separator)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NAMES: BlockNames = BlockNames {
        words: "snippet",
        inside: "list",
    };

    fn read(blocks: &Value, references: &Value) -> Surface {
        read_surface(NAMES, Some(blocks), Some(references), "/text_blocks")
    }

    #[test]
    fn every_part_of_a_block_becomes_a_line() {
        let blocks = json!([
            { "snippet": "First", "reference_indexes": [7] },
            { "code": "let a = 1;", "list": [{ "snippet": "Inside", "reference_indexes": [4, 4] }, {}] },
            { "table": { "headers": ["Name", 1, "Price"], "rows": [["A", "", "2"], "no row", []] } },
            "no block",
        ]);
        let references = json!([
            { "index": 4, "link": "https://example.org/a", "title": "A", "snippet": "About A" },
            { "index": 7, "link": "https://www.google.com/url?q=b" },
        ]);
        let surface = read(&blocks, &references);
        assert_eq!(
            surface.text,
            "First\nlet a = 1;\nInside\nName | Price\nA | 2"
        );
        assert!(!surface.is_incomplete);
        let citations = surface.citations.expect("the sources");
        assert_eq!(citations[0].excerpt.as_deref(), Some("About A"));
        assert_eq!(citations[1].url, None);
        let inside = &surface.passages[&0];
        assert_eq!(
            (inside.count, inside.attachment),
            (1, Attachment::ProviderBlock)
        );
        assert_eq!(
            inside.passages[0].block_path.as_deref(),
            Some("/text_blocks/1/list/0")
        );
        assert_eq!(surface.passages[&1].passages[0].quote, "First");
    }

    #[test]
    fn an_id_that_names_no_source_or_two_ties_nothing() {
        let sources = json!([{ "index": 1 }, { "index": 1 }, { "index": -1 }, { "index": "2" }]);
        let doubled = read(
            &json!([{ "snippet": "a", "reference_indexes": [1] }]),
            &sources,
        );
        assert!(doubled.passages.is_empty());
        assert!(!doubled.is_incomplete);
        for id in [json!(2), json!(-1), json!("1"), json!(null)] {
            let unknown = read(
                &json!([{ "snippet": "a", "reference_indexes": [id] }]),
                &sources,
            );
            assert!(unknown.is_incomplete);
        }
        let silent = read(
            &json!([{ "reference_indexes": [0] }]),
            &json!([{ "index": 0 }]),
        );
        assert!(silent.passages.is_empty());
    }

    #[test]
    fn a_missing_list_is_not_an_empty_one() {
        assert_eq!(read(&json!([]), &json!({})).citations, None);
        assert_eq!(read(&json!([]), &json!([])).citations, Some(Vec::new()));
    }

    #[test]
    fn blocks_too_deep_in_each_other_are_left_out() {
        let mut block = json!({ "snippet": "deepest" });
        for _ in 0..40 {
            block = json!({ "snippet": "a", "list": [block] });
        }
        let surface = read(&json!([block]), &json!([]));
        assert!(surface.is_incomplete);
        assert_eq!(surface.text.lines().count(), DEEPEST);
    }

    #[test]
    fn the_first_three_passages_of_a_source_are_kept_and_all_are_counted() {
        let blocks: Vec<Value> = (0..5)
            .map(|number| json!({ "snippet": format!("words {number}"), "reference_indexes": [0] }))
            .collect();
        let surface = read(&json!(blocks), &json!([{ "index": 0 }]));
        let kept = &surface.passages[&0];
        assert_eq!((kept.count, kept.passages.len()), (5, 3));
    }
}
