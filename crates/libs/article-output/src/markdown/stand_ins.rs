// SPDX-License-Identifier: Apache-2.0
//! Characters that stand in for others while a text is read.
//!
//! Whether `*` marks the start or the end of strong text depends on the characters next to it. The old library took an
//! emoji or another symbol above U+FFFF for a letter there, U+FEFF for a space and U+0085 for a letter; the crate does
//! not. So it gets a letter or a space of the same length instead, one that the text does not hold.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use markdown::mdast::Node;

const LETTERS_OF_FOUR_BYTES: RangeInclusive<char> = '\u{20000}'..='\u{2a6df}';
const LETTERS_OF_TWO_BYTES: RangeInclusive<char> = '\u{100}'..='\u{17f}';
const SPACES_OF_THREE_BYTES: RangeInclusive<char> = '\u{2000}'..='\u{200a}';

/// The characters of a text that others stand in for.
pub(super) struct StandIns {
    /// The stand-in of each character.
    by_character: BTreeMap<char, char>,
    /// A space the text does not hold, to mark places in it with.
    space: Option<char>,
}

/// The characters one can be taken from for this one, if it needs a stand-in.
fn candidates(character: char) -> Option<RangeInclusive<char>> {
    match character {
        '\u{feff}' => Some(SPACES_OF_THREE_BYTES),
        '\u{85}' => Some(LETTERS_OF_TWO_BYTES),
        '\u{10000}'.. if !character.is_alphanumeric() => Some(LETTERS_OF_FOUR_BYTES),
        _ => None,
    }
}

impl StandIns {
    /// Finds a stand-in for each character that needs one. When the text already holds all candidates, the character
    /// stays.
    pub(super) fn new(text: &str) -> Self {
        let mut by_character = BTreeMap::new();
        let mut letters = LETTERS_OF_FOUR_BYTES;
        for character in text.chars() {
            let Some(mut range) = candidates(character) else {
                continue;
            };
            if by_character.contains_key(&character) {
                continue;
            }
            let free = |one: &char| !text.contains(*one);
            let found = if range == LETTERS_OF_FOUR_BYTES {
                letters.find(free)
            } else {
                range.find(free)
            };
            by_character.extend(found.map(|stand_in| (character, stand_in)));
        }
        let in_use =
            |one: &char| text.contains(*one) || by_character.values().any(|used| used == one);
        let mut spaces = SPACES_OF_THREE_BYTES;
        let space = spaces.find(|one| !in_use(one));
        Self {
            by_character,
            space,
        }
    }

    /// The space places are marked with. None when the text holds spaces of every kind.
    pub(super) fn space(&self) -> Option<char> {
        self.space
    }

    /// The text with the stand-ins. NUL has no place in HTML, so it is read as the replacement character.
    pub(super) fn put_in(&self, text: &str) -> String {
        let replaced = |character| match character {
            '\0' => '\u{fffd}',
            other => *self.by_character.get(&other).unwrap_or(&other),
        };
        // At the start of a text U+FEFF says how it is stored. The crate leaves it out there, as it should.
        let content = text.strip_prefix('\u{feff}').unwrap_or(text);
        let start = text[..text.len() - content.len()].chars();
        start.chain(content.chars().map(replaced)).collect()
    }

    /// Puts the characters back in a node of the tree, and leaves out the marks with the blanks behind them.
    pub(super) fn take_out(&self, node: &mut Node) {
        for text in texts(node) {
            if !self.by_character.is_empty() {
                *text = self.taken_out(text);
            }
            if let Some(space) = self.space
                && text.contains(space)
            {
                *text = without_marks(text, space);
            }
        }
    }

    fn taken_out(&self, text: &str) -> String {
        let original = |character: char| {
            let mut pairs = self.by_character.iter();
            let pair = pairs.find(|(_, stand_in)| **stand_in == character);
            pair.map_or(character, |(original, _)| *original)
        };
        text.chars().map(original).collect()
    }
}

fn without_marks(text: &str, mark: char) -> String {
    let mut parts = text.split(mark);
    let first = parts.next().unwrap_or_default();
    let rest = parts.map(|part| part.trim_start_matches([' ', '\t']));
    std::iter::once(first).chain(rest).collect()
}

/// The texts a node holds itself.
fn texts(node: &mut Node) -> Vec<&mut String> {
    match node {
        Node::Text(one) => vec![&mut one.value],
        Node::InlineCode(one) => vec![&mut one.value],
        Node::Html(one) => vec![&mut one.value],
        Node::Code(one) => [Some(&mut one.value), one.lang.as_mut()]
            .into_iter()
            .flatten()
            .collect(),
        Node::Link(one) => [Some(&mut one.url), one.title.as_mut()]
            .into_iter()
            .flatten()
            .collect(),
        Node::Image(one) => {
            let texts = [Some(&mut one.url), Some(&mut one.alt), one.title.as_mut()];
            texts.into_iter().flatten().collect()
        }
        Node::Definition(one) => {
            let texts = [
                Some(&mut one.url),
                Some(&mut one.identifier),
                one.title.as_mut(),
            ];
            texts.into_iter().flatten().collect()
        }
        Node::LinkReference(one) => vec![&mut one.identifier],
        Node::ImageReference(one) => vec![&mut one.identifier, &mut one.alt],
        Node::FootnoteReference(one) => vec![&mut one.identifier],
        Node::FootnoteDefinition(one) => vec![&mut one.identifier],
        _ => Vec::new(),
    }
}
