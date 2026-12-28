// SPDX-License-Identifier: Apache-2.0
//! What a text weighs: how many words it has, whether two texts are the same, and how alike they are.

use ever_pinler_audit_rule_api::Text;
use ever_pinler_text_rules::characters::{is_letter_or_number, is_space};
use sha2::{Digest, Sha256};

/// The longest main part that is kept. The hash covers all of it.
pub const LONGEST_CONTENT: usize = 60_000;
/// How many words in a row count as one mark of a text.
const SHINGLE: usize = 3;

/// Takes a text piece by piece and keeps one space between its words and one line end between its paragraphs.
#[derive(Debug, Default)]
pub(crate) struct Prose {
    content: String,
    is_cut: bool,
    words: u32,
    hash: Sha256,
    likeness: Likeness,
    /// The word that is being read, in lower case.
    word: String,
    /// What has to stand before the next character.
    gap: Option<char>,
}

impl Prose {
    /// Takes the next piece. It may end inside a word.
    pub(crate) fn push(&mut self, text: &str) {
        for character in text.chars() {
            self.take(character);
        }
    }

    /// Ends the paragraph.
    pub(crate) fn end_line(&mut self) {
        self.end_word();
        if !self.content.is_empty() {
            self.gap = Some('\n');
        }
    }

    fn take(&mut self, character: char) {
        if is_space(character) {
            self.end_word();
            if self.gap.is_none() && !self.content.is_empty() {
                self.gap = Some(' ');
            }
            return;
        }
        self.keep(character);
        if is_ideograph(character) {
            self.end_word();
            self.word.push(character);
            self.end_word();
        } else if is_letter_or_number(character) {
            self.word.extend(character.to_lowercase());
        } else if !joins(character) {
            self.end_word();
        }
    }

    fn keep(&mut self, character: char) {
        if self.is_cut {
            return;
        }
        let gap = self.gap.take();
        let needed = character.len_utf8() + usize::from(gap.is_some());
        if self.content.len() + needed > LONGEST_CONTENT {
            self.is_cut = true;
            return;
        }
        self.content.extend(gap);
        self.content.push(character);
    }

    fn end_word(&mut self) {
        if self.word.is_empty() {
            return;
        }
        self.words = self.words.saturating_add(1);
        self.hash.update(self.word.as_bytes());
        self.hash.update(b" ");
        self.likeness.take(&self.word);
        self.word.clear();
    }

    pub(crate) fn words(&self) -> u32 {
        self.words + u32::from(!self.word.is_empty())
    }

    /// The text with its figures. `words_of_page` is what the whole page has.
    pub(crate) fn finish(mut self, words_of_page: u32) -> Text {
        self.end_word();
        Text {
            words: self.words,
            words_of_page,
            hash: hex(&self.hash.finalize()[..16]),
            likeness: format!("{:016x}", self.likeness.finish()),
            content: self.content,
            is_cut: self.is_cut,
        }
    }
}

/// An apostrophe or a hyphen between two letters belongs to the word.
fn joins(character: char) -> bool {
    matches!(character, '\'' | '\u{2019}' | '-' | '\u{ad}')
}

/// Scripts that put no space between words. Each character counts as a word there, as writers count them.
fn is_ideograph(character: char) -> bool {
    matches!(character,
        '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{323af}')
}

/// 64 bits in which each run of three words has a say, so two texts that share most runs share most bits.
#[derive(Debug)]
struct Likeness {
    votes: [i32; 64],
    recent: Vec<u64>,
}

impl Default for Likeness {
    fn default() -> Self {
        Self {
            votes: [0; 64],
            recent: Vec::with_capacity(SHINGLE),
        }
    }
}

impl Likeness {
    fn take(&mut self, word: &str) {
        if self.recent.len() == SHINGLE {
            self.recent.remove(0);
        }
        self.recent.push(mix(word.bytes()));
        let is_full = self.recent.len() == SHINGLE;
        if is_full {
            self.vote();
        }
    }

    fn vote(&mut self) {
        let bytes = self.recent.iter().flat_map(|word| word.to_le_bytes());
        let mark = mix(bytes);
        for (bit, votes) in self.votes.iter_mut().enumerate() {
            let is_set = mark >> bit & 1 == 1;
            *votes += if is_set { 1 } else { -1 };
        }
    }

    fn finish(mut self) -> u64 {
        let is_short = self.votes.iter().all(|votes| *votes == 0);
        if is_short && !self.recent.is_empty() {
            self.vote();
        }
        let bits = self.votes.iter().enumerate();
        bits.filter(|(_, votes)| **votes > 0)
            .fold(0, |all, (bit, _)| all | 1 << bit)
    }
}

/// FNV-1a with a last round that spreads the bits. It only has to be even, not safe.
fn mix(bytes: impl Iterator<Item = u8>) -> u64 {
    let start = 0xcbf2_9ce4_8422_2325_u64;
    let folded = bytes.fold(start, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let spread = (folded ^ (folded >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    spread ^ (spread >> 33)
}

/// In how many of the 64 bits two texts differ. Nothing for a text that is no such figure.
#[must_use]
pub fn distance(one: &str, other: &str) -> Option<u32> {
    let read = |text| u64::from_str_radix(text, 16).ok();
    Some((read(one)? ^ read(other)?).count_ones())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// A short text on one line, cut at so many characters.
pub(crate) fn one_line(text: &str, longest: usize) -> String {
    let words: Vec<&str> = text
        .split(is_space)
        .filter(|word| !word.is_empty())
        .collect();
    let line = words.join(" ");
    match line.char_indices().nth(longest) {
        Some((end, _)) => line[..end].to_owned(),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(of: &str) -> Text {
        let mut prose = Prose::default();
        prose.push(of);
        let words = prose.words();
        prose.finish(words)
    }

    #[test]
    fn words_are_counted_in_every_script() {
        assert_eq!(text("Don't count 2 well-known things - twice!").words, 6);
        assert_eq!(text("\u{6771}\u{4eac}\u{30bf}\u{30ef}\u{30fc}").words, 5);
        assert_eq!(
            text("\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442}, \u{43c}\u{438}\u{440}").words,
            2
        );
        assert_eq!(text(" \n\t ").words, 0);
    }

    #[test]
    fn a_text_is_the_same_whatever_its_spaces_and_capitals() {
        let one = text("The  quick\nbrown fox.");
        assert_eq!(one.hash, text("the quick brown FOX").hash);
        assert_ne!(one.hash, text("the quick brown cat").hash);
        assert_eq!(one.content, "The quick brown fox.");
    }

    #[test]
    fn a_piece_may_end_inside_a_word() {
        let mut prose = Prose::default();
        prose.push("quick");
        prose.push("silver and");
        prose.end_line();
        prose.end_line();
        prose.push(" gold ");
        let read = prose.finish(3);
        assert_eq!((read.words, &*read.content), (3, "quicksilver and\ngold"));
    }

    #[test]
    fn alike_texts_have_alike_figures() {
        let long = |changed: &str| {
            let words = (0..400).map(|index| format!("word{index}"));
            let text: Vec<String> = words.collect();
            format!(
                "{} {changed} {}",
                text[..200].join(" "),
                text[200..].join(" ")
            )
        };
        let one = text(&long("red shoes"));
        let close = distance(&one.likeness, &text(&long("blue shoes")).likeness);
        assert!(close.is_some_and(|bits| bits <= 6), "{close:?}");
        let other: Vec<String> = (900..1300).map(|index| format!("item{index}")).collect();
        let far = distance(&one.likeness, &text(&other.join(" ")).likeness);
        assert!(far.is_some_and(|bits| bits > 15), "{far:?}");
        assert_eq!(distance("x", &one.likeness), None);
    }

    #[test]
    fn a_long_text_is_cut_and_still_counted_whole() {
        let read = text(&"word ".repeat(20_000));
        assert_eq!(read.words, 20_000);
        assert!(read.is_cut);
        assert!(read.content.len() <= LONGEST_CONTENT);
    }

    #[test]
    fn a_line_is_cut_between_characters() {
        assert_eq!(one_line(" a \n b\u{e9}c ", 4), "a b\u{e9}");
    }
}
