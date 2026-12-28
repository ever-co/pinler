// SPDX-License-Identifier: Apache-2.0
//! Words, the key of a topic, slugs, and finding a name in a text.

use unicode_normalization::UnicodeNormalization;

use crate::characters::{is_ascii_word, is_letter_or_number};
use crate::limits;

/// The last part of a page address on a destination's site is cut here.
const DESTINATION_SLUG: usize = 80;

/// The words of a text in lower case with one space between them. Everything that is neither a letter nor a number
/// separates words, and different ways to write the same character count as one.
pub fn words(text: &str) -> String {
    let normal: String = text.nfkc().collect();
    joined_words(&normal.to_lowercase())
}

fn joined_words(text: &str) -> String {
    let parts = text.split(|character| !is_letter_or_number(character));
    let filled: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    filled.join(" ")
}

/// Two headlines with the same key are the same topic: they differ only by a year or punctuation.
pub fn text_key(text: &str) -> String {
    words(&without_years(text))
}

/// Puts a space where a year from 1900 to 2099 stands on its own.
fn without_years(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    let mut inside_word = false;
    while let Some(character) = rest.chars().next() {
        let year = rest.get(..4).filter(|year| !inside_word && is_year(year));
        let stands_alone = year.is_some() && !rest[4..].starts_with(is_ascii_word);
        if stands_alone {
            kept.push(' ');
            rest = &rest[4..];
            continue;
        }
        kept.push(character);
        inside_word = is_ascii_word(character);
        rest = &rest[character.len_utf8()..];
    }
    kept
}

fn is_year(text: &str) -> bool {
    let century = text.starts_with("19") || text.starts_with("20");
    century && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The last part of the address of an article: `Crème brûlée & café` becomes `creme-brulee-cafe`.
pub fn slug(text: &str) -> String {
    let plain: String = text
        .nfkd()
        .filter(|character| !is_accent(*character))
        .collect();
    let mut slug = hyphenated(&plain.to_lowercase());
    slug.truncate(limits::content::SLUG);
    slug.truncate(slug.trim_end_matches('-').len());
    slug
}

fn is_accent(character: char) -> bool {
    matches!(character, '\u{300}'..='\u{36f}')
}

/// The slug of an entry in a list of another site. An accent separates here, so `Crème` becomes `cre-me`, and a cut can
/// leave a hyphen at the end. Entries that were sent before carry such slugs.
pub fn destination_slug(text: &str) -> String {
    let normal: String = text.to_lowercase().nfkd().collect();
    let mut slug = hyphenated(&normal);
    slug.truncate(DESTINATION_SLUG);
    slug
}

/// Letters and digits of ASCII, with a hyphen for everything between them.
fn hyphenated(text: &str) -> String {
    let parts = text.split(|character: char| !matches!(character, 'a'..='z' | '0'..='9'));
    let filled: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    filled.join("-")
}

/// A heading as it is compared: the text of its links, in words.
pub fn heading_key(heading: &str) -> String {
    joined_words(&with_link_texts(heading).to_lowercase())
}

/// Replaces every `[text](address)` by its text.
fn with_link_texts(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let (before, from_bracket) = rest.split_at(start);
        kept.push_str(before);
        if let Some((label, after)) = link_at(from_bracket) {
            kept.push_str(label);
            rest = after;
        } else {
            kept.push('[');
            rest = &from_bracket[1..];
        }
    }
    kept.push_str(rest);
    kept
}

/// The label of a link at the start of the text, and what follows the link.
fn link_at(text: &str) -> Option<(&str, &str)> {
    let (label, after_label) = text.strip_prefix('[')?.split_once(']')?;
    let (_, after) = after_label.strip_prefix('(')?.split_once(')')?;
    Some((label, after))
}

/// Whether a text names a term. Only whole words count: `ai` is not in `said`, and `acme.com` is in `Acme.com review`.
pub fn mentions(text: &str, term: &str) -> bool {
    let wanted = words(term);
    if wanted.is_empty() {
        return false;
    }
    format!(" {} ", words(text)).contains(&format!(" {wanted} "))
}

/// The first of the terms a text names.
pub fn first_mention<'a, T: AsRef<str>>(text: &str, terms: &'a [T]) -> Option<&'a str> {
    terms
        .iter()
        .map(AsRef::as_ref)
        .find(|term| mentions(text, term))
}

/// Whether the text of a listing names an address such as `acme/pg`, where `acme/pg-bridge` and `acme/pg.js` are others.
/// The text must be in lower case already, the term may be in any.
pub fn names_address(lower_text: &str, term: &str) -> bool {
    let wanted = term.to_lowercase();
    lower_text.char_indices().any(|(start, _)| {
        let Some(after) = lower_text[start..].strip_prefix(wanted.as_str()) else {
            return false;
        };
        let begins = !lower_text[..start].ends_with(belongs_to_address);
        begins && !goes_on(after)
    })
}

fn belongs_to_address(character: char) -> bool {
    matches!(character, 'a'..='z' | '0'..='9' | '_' | '-')
}

fn goes_on(after: &str) -> bool {
    let ending = after.strip_prefix('.');
    let has_ending =
        ending.is_some_and(|rest| rest.starts_with(|next| matches!(next, 'a'..='z' | '0'..='9')));
    after.starts_with(belongs_to_address) || has_ending
}
