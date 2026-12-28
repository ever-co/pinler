// SPDX-License-Identifier: Apache-2.0
//! The links and the plain words of an answer written in Markdown. Code, pictures and escaped brackets are neither.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use ever_pinler_article_output::TreeWork;
use markdown::ParseOptions;
use markdown::mdast::{Definition, Node};
use url::Url;

use crate::citations::citation_url;

/// Where an answer links to a page, with the words of the link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Linked {
    pub(crate) place: Range<usize>,
    pub(crate) words: String,
}

/// The links of an answer by their address, each in the order of the text. An answer that cannot be read has none, and
/// its list of sources stays.
pub(crate) fn links(answer: &str) -> BTreeMap<Url, Vec<Linked>> {
    links_within(answer, &TreeWork::default())
}

/// The same for one piece of an answer. All its pieces together may take the time of one.
pub(crate) fn links_within(answer: &str, work: &TreeWork) -> BTreeMap<Url, Vec<Linked>> {
    let mut found: BTreeMap<Url, Vec<Linked>> = BTreeMap::new();
    if !answer.contains('[') {
        return found;
    }
    let Some(tree) = work.read(answer, ParseOptions::default()) else {
        return found;
    };
    let mut targets = BTreeMap::new();
    let mut linking = Vec::new();
    for node in in_order(tree.root(), |_| true) {
        match node {
            Node::Definition(Definition {
                identifier, url, ..
            }) => {
                targets.entry(identifier.as_str()).or_insert(url.as_str());
            }
            Node::Link(_) | Node::LinkReference(_) => linking.push(node),
            _ => {}
        }
    }
    for node in linking {
        let target = match node {
            Node::Link(link) => Some(link.url.as_str()),
            Node::LinkReference(link) => targets.get(link.identifier.as_str()).copied(),
            _ => None,
        };
        let place = place(node).filter(|place| starts_with(answer, place, '['));
        if let Some((url, place)) = target.and_then(citation_url).zip(place) {
            let words = words(node);
            found.entry(url).or_default().push(Linked { place, words });
        }
    }
    found
}

/// The places of the plain text of an answer: no code, no link, and no paragraph with HTML in it. None when the answer
/// cannot be read.
pub(crate) fn plain_places(answer: &str) -> Option<Vec<Range<usize>>> {
    let tree = TreeWork::default().read(answer, ParseOptions::default())?;
    let nodes = in_order(tree.root(), is_plain);
    let texts = nodes
        .into_iter()
        .filter(|node| matches!(node, Node::Text(_)));
    Some(texts.filter_map(place).collect())
}

fn is_plain(node: &Node) -> bool {
    match node {
        Node::Link(_) | Node::LinkReference(_) => false,
        Node::Paragraph(paragraph) => {
            let mut children = paragraph.children.iter();
            !children.any(|child| matches!(child, Node::Html(_)))
        }
        _ => true,
    }
}

/// The nodes from the first to the last, each before what is inside it. What is inside one that `enters` refuses is
/// left out.
fn in_order(root: &Node, enters: impl Fn(&Node) -> bool) -> Vec<&Node> {
    let mut nodes = Vec::new();
    let mut waiting = vec![root];
    while let Some(node) = waiting.pop() {
        nodes.push(node);
        if enters(node) {
            waiting.extend(node.children().into_iter().flatten().rev());
        }
    }
    nodes
}

fn words(link: &Node) -> String {
    let said = in_order(link, |_| true)
        .into_iter()
        .filter_map(|node| match node {
            Node::Text(text) => Some(text.value.as_str()),
            Node::InlineCode(code) => Some(code.value.as_str()),
            _ => None,
        });
    said.collect()
}

fn place(node: &Node) -> Option<Range<usize>> {
    let position = node.position()?;
    Some(position.start.offset..position.end.offset)
}

fn starts_with(answer: &str, place: &Range<usize>, sign: char) -> bool {
    let from = answer.get(place.clone());
    from.is_some_and(|from| from.starts_with(sign))
}

/// The numbers of an answer's markers, `[[1]]` or `[[1, 2]]`, with the place of each marker.
pub(crate) fn markers(answer: &str, place: &Range<usize>) -> Vec<(Range<usize>, BTreeSet<u64>)> {
    let mut found = Vec::new();
    let mut from = place.start;
    while let Some(start) = next_opening(answer, from, place.end) {
        let read = answer.get(start..place.end).and_then(marker);
        let Some((length, numbers)) = read else {
            from = start + 1;
            continue;
        };
        let end = start + length;
        if stands_alone(answer, start, end) {
            found.push((start..end, numbers));
        }
        from = end;
    }
    found
}

fn next_opening(answer: &str, from: usize, end: usize) -> Option<usize> {
    let ahead = answer.get(from..end)?;
    ahead.find("[[").map(|start| from + start)
}

/// The length of the marker a text starts with, and its numbers. A number too large to be one is the largest.
fn marker(text: &str) -> Option<(usize, BTreeSet<u64>)> {
    let inside = text.strip_prefix("[[")?;
    let end = inside.find(|sign: char| !matches!(sign, '0'..='9' | ',' | ' ' | '\t'))?;
    let (listed, behind) = inside.split_at(end);
    let is_blank = |sign| matches!(sign, ' ' | '\t');
    if !behind.starts_with("]]") || listed.starts_with(is_blank) || listed.ends_with(is_blank) {
        return None;
    }
    let numbers = listed
        .split(',')
        .map(|number| whole_number(number.trim_matches(is_blank)));
    Some((end + 4, numbers.collect::<Option<_>>()?))
}

fn whole_number(digits: &str) -> Option<u64> {
    let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| digits.parse().unwrap_or(u64::MAX))
}

/// Whether no backslash takes the meaning of a marker, and no third bracket stands at its side.
fn stands_alone(answer: &str, start: usize, end: usize) -> bool {
    let before = answer.get(..start).unwrap_or_default();
    let slashes = before
        .bytes()
        .rev()
        .take_while(|byte| *byte == b'\\')
        .count();
    let behind = answer.get(end..).unwrap_or_default();
    slashes.is_multiple_of(2) && !before.ends_with('[') && !behind.starts_with(']')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(answer: &str) -> Vec<(String, Vec<(&str, String)>)> {
        let links = links(answer).into_iter();
        let read = links.map(|(url, places)| {
            let places = places.into_iter();
            let places = places.map(|one| (answer.get(one.place).unwrap_or_default(), one.words));
            (url.into(), places.collect())
        });
        read.collect()
    }

    #[test]
    fn a_link_is_known_by_the_address_it_leads_to() {
        let answer = "See [the *guide* `now`](https://example.org/a), [again][one] and <https://example.org/b>.\n\n\
                      `[code](https://example.org/c)` ![picture](https://example.org/d) \\[no](https://example.org/e)\n\n\
                      [one]: https://EXAMPLE.org/a";
        let first = "[the *guide* `now`](https://example.org/a)";
        let places = vec![
            (first, "the guide now".to_owned()),
            ("[again][one]", "again".to_owned()),
        ];
        assert_eq!(
            found(answer),
            [("https://example.org/a".to_owned(), places)]
        );
    }

    #[test]
    fn an_answer_that_would_take_minutes_to_read_has_no_links() {
        let heavy = "*[".repeat(100_000);
        assert!(links(&heavy).is_empty());
        assert_eq!(plain_places(&heavy), None);
        assert!(links("no link").is_empty());
    }

    #[test]
    fn a_marker_is_a_list_of_numbers_in_two_brackets() {
        let read = |answer: &str| -> Vec<(String, Vec<u64>)> {
            let found = markers(answer, &(0..answer.len())).into_iter();
            let read = found.map(|(place, numbers)| {
                let text = answer.get(place).unwrap_or_default();
                (text.to_owned(), numbers.into_iter().collect())
            });
            read.collect()
        };
        assert_eq!(
            read("a [[1]] b [[2 ,\t3,2]]"),
            [
                ("[[1]]".to_owned(), vec![1]),
                ("[[2 ,\t3,2]]".to_owned(), vec![2, 3]),
            ]
        );
        for none in [
            "[[]]", "[[ 1]]", "[[1 ]]", "[[a]]", "[[1,]]", "[[1]", "[[[1]]", "[[1]]]", "\\[[1]]",
            "[[1;2]]", "[[-1]]",
        ] {
            assert!(read(none).is_empty(), "{none}");
        }
        assert_eq!(read("\\\\[[1]]").len(), 1);
        let long = format!("[[{}]]", "9".repeat(40));
        assert_eq!(read(&long), [(long.clone(), vec![u64::MAX])]);
    }
}
