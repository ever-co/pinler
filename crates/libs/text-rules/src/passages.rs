// SPDX-License-Identifier: Apache-2.0
//! What a message quotes, links and claims, so a check can look for it on the page or in the product profile.

use crate::characters::{is_ascii_word, is_letter, is_letter_or_number, is_space, trim};
use crate::words::words;

/// A shorter quote is a name or a figure of speech.
const QUOTE_WORDS: usize = 4;
const QUOTE_CHARACTERS: usize = 8;

/// The passages of at least four words a text quotes, in double quotes of any style or in typographic single quotes.
///
/// A straight double quote opens only before a word and closes only after one, so the inch mark of `27"` pairs with
/// nothing. A `’` before a letter is an apostrophe. Plain apostrophes are never quotes.
pub fn quoted_passages(text: &str) -> Vec<&str> {
    let mut passages = Vec::new();
    let mut from = 0;
    while let Some(opening) = text[from..].chars().next() {
        let start = from + opening.len_utf8();
        let Some(inside) = quote_at(text, from, opening) else {
            from = start;
            continue;
        };
        let closing = text[start + inside.len()..].chars().next();
        from = start + inside.len() + closing.map_or(0, char::len_utf8);
        let passage = trim(inside);
        if words(passage).split(' ').count() >= QUOTE_WORDS {
            passages.push(passage);
        }
    }
    passages
}

/// What stands inside the quote that `opening` begins at `position`, if it begins one.
fn quote_at(text: &str, position: usize, opening: char) -> Option<&str> {
    let rest = &text[position + opening.len_utf8()..];
    let end = match opening {
        '“' => closed_by(rest, &['“', '”'], &['”']),
        '„' => closed_by(rest, &['„', '“', '”'], &['“', '”']),
        '«' => closed_by(rest, &['«', '»'], &['»']),
        '"' => {
            let free = !text[..position].ends_with(is_letter_or_number);
            closed_by(rest, &['"'], &['"']).filter(|end| free && hugs_words(rest, *end))
        }
        '‘' => {
            let free = !text[..position].ends_with(is_letter_or_number);
            single_quote_end(rest).filter(|_| free)
        }
        _ => None,
    };
    let inside = &rest[..end?];
    Some(inside).filter(|inside| inside.chars().count() >= QUOTE_CHARACTERS)
}

/// Where the first of `marks` stands, if that one closes the quote.
fn closed_by(rest: &str, marks: &[char], closing: &[char]) -> Option<usize> {
    let end = rest.find(marks)?;
    Some(end).filter(|end| rest[*end..].starts_with(closing))
}

/// A straight quote has no space inside its marks and no word directly outside.
fn hugs_words(rest: &str, end: usize) -> bool {
    let inside = &rest[..end];
    let after = &rest[end + 1..];
    let spaced = inside.starts_with(is_space) || inside.ends_with(is_space);
    !spaced && !after.starts_with(is_letter_or_number)
}

fn single_quote_end(rest: &str) -> Option<usize> {
    let (end, mark) = rest
        .char_indices()
        .find(|(position, character)| match character {
            '‘' => true,
            '’' => !rest[position + character.len_utf8()..].starts_with(is_letter),
            _ => false,
        })?;
    (mark == '’').then_some(end)
}

/// The web addresses a text holds, without the punctuation of the sentence they stand in.
pub fn links_in_text(text: &str) -> Vec<&str> {
    let mut links = Vec::new();
    let mut from = 0;
    while let Some(character) = text[from..].chars().next() {
        let starts_word = !text[..from].ends_with(is_ascii_word);
        let Some(length) = link_length(&text[from..]).filter(|_| starts_word) else {
            from += character.len_utf8();
            continue;
        };
        let link = &text[from..from + length];
        links.push(link.trim_end_matches(['.', ',', ';', ':', '!', '?']));
        from += length;
    }
    links
}

fn link_length(text: &str) -> Option<usize> {
    let scheme = ["https://", "http://"].into_iter().find(|scheme| {
        let start = text.get(..scheme.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })?;
    let rest = &text[scheme.len()..];
    let length = rest.find(ends_link).unwrap_or(rest.len());
    (length > 0).then_some(scheme.len() + length)
}

fn ends_link(character: char) -> bool {
    let mark = matches!(
        character,
        '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}'
    );
    mark || is_space(character)
}

/// Whether a text says a number, and not only as a part of another: 40 is not in 2040, 140 or 40.5.
pub fn says_number(text: &str, number: &str) -> bool {
    text.char_indices().any(|(start, _)| {
        let Some(after) = text[start..].strip_prefix(number) else {
            return false;
        };
        !ends_in_number(&text[..start]) && !starts_with_number(after)
    })
}

fn ends_in_number(text: &str) -> bool {
    let without_mark = text.strip_suffix(['.', ',']).unwrap_or(text);
    without_mark.ends_with(|last: char| last.is_ascii_digit())
}

fn starts_with_number(text: &str) -> bool {
    let without_mark = text.strip_prefix(['.', ',']).unwrap_or(text);
    without_mark.starts_with(|first: char| first.is_ascii_digit())
}
