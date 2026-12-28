// SPDX-License-Identifier: Apache-2.0
//! What others wrote about a person, and what of it no reader may see.
//!
//! Anybody can sign up somebody else, with a name like "Look at evil.example". Most mail programs make a link of such words
//! by themselves, and our mail would carry the link of a stranger to a person who never asked for it. So such a value
//! counts as missing: the person is greeted with the other words, or gets no message.

use std::ops::Range;

use ever_pinler_templates_api::{FieldName, WhyMissing};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::endings::{is_a_legal_form, is_an_ending};
use crate::values::takes_no_place;

/// How the names of all fields begin that say something about the person. They wrote it themselves in a form, or it came
/// with a list. The names of every other field are those of whoever sends, whose own words stay as they are.
const OF_THE_PERSON: &str = "contact.";

/// The one field of a person that is an address by itself.
const ADDRESS: &str = "contact.email";

/// The fields that a project added. They hold more than names, such as the number of an order.
const OF_THE_PROJECT: &str = "contact.custom.";

/// A name with more letters is a message.
const LONGEST_NAME: usize = 80;

/// A name with so many digits holds a phone number.
const PHONE_NUMBER: usize = 7;

/// Whether others wrote the value of this field.
pub(crate) fn is_of_others(field: &FieldName) -> bool {
    field.as_str().starts_with(OF_THE_PERSON) && field.as_str() != ADDRESS
}

/// Why no reader may see this value, if there is a reason.
pub(crate) fn refused(field: &FieldName, words: &str) -> Option<WhyMissing> {
    if !is_of_others(field) {
        return None;
    }
    if !web_addresses(words).is_empty() {
        return Some(WhyMissing::LooksLikeAWebAddress);
    }
    if field.as_str().starts_with(OF_THE_PROJECT) {
        return None;
    }
    let letters = words.chars().filter(|letter| !takes_no_place(*letter));
    if letters.clone().count() > LONGEST_NAME {
        return Some(WhyMissing::TooLong);
    }
    let digits = letters.filter(|letter| letter.is_numeric()).count();
    (digits >= PHONE_NUMBER).then_some(WhyMissing::HoldsANumber)
}

/// A letter as a mail program compares it, and where the one it was made of begins and ends in the text.
#[derive(Clone, Copy)]
struct Letter {
    is: char,
    begins: usize,
    ends: usize,
}

/// The places in a text of which a mail program could make a link, from the first byte to the last.
///
/// - a word with a dot in front of an ending that sites have, such as "evil.example". "J.Smith" is none;
/// - whatever stands behind "www." or "://";
/// - the number of a computer, such as 192.0.2.1.
pub(crate) fn web_addresses(text: &str) -> Vec<Range<usize>> {
    let letters = plain(text);
    let mut found = Vec::new();
    let mut at = 0;
    while at < letters.len() {
        if !belongs_to_an_address(letters[at].is) {
            at += 1;
            continue;
        }
        let rest = &letters[at..];
        let length = rest.iter().take_while(|one| belongs_to_an_address(one.is));
        let end = at + length.count();
        if is_a_web_address(&letters, at..end) {
            found.push(letters[at].begins..letters[end - 1].ends);
        }
        at = end;
    }
    found.extend(behind_a_protocol(&letters));
    found
}

/// The text as a mail program compares it: small letters, one form of each letter and of the dot, and nothing that takes no
/// place. Such a character parts a site for us, and not for every program.
fn plain(text: &str) -> Vec<Letter> {
    let shown = text
        .char_indices()
        .filter(|(_, letter)| !takes_no_place(*letter));
    let letters = shown.flat_map(|(begins, letter)| {
        let ends = begins + letter.len_utf8();
        let forms = std::iter::once(letter).nfkc().flat_map(char::to_lowercase);
        forms.map(move |is| Letter {
            is: if is == '\u{3002}' { '.' } else { is },
            begins,
            ends,
        })
    });
    letters.collect()
}

fn belongs_to_an_address(letter: char) -> bool {
    letter.is_alphanumeric() || is_combining_mark(letter) || matches!(letter, '.' | '-')
}

fn is_a_web_address(letters: &[Letter], place: Range<usize>) -> bool {
    let word: String = letters[place.clone()].iter().map(|one| one.is).collect();
    let word: String = word.nfkc().collect();
    let labels: Vec<&str> = word.split('.').collect();
    let has_letters = |label: &str| label.contains(char::is_alphanumeric);
    let begins_like_a_site = |two: &[&str]| two[0] == "www" && has_letters(two[1]);
    if labels.windows(2).any(begins_like_a_site) || labels.windows(4).any(is_a_number) {
        return true;
    }
    let ends_like_a_site = |two: &[&str]| has_letters(two[0]) && is_like(two[1]);
    labels.windows(2).any(ends_like_a_site)
        && !(is_a_legal_form(word.trim_matches('.')) && stands_alone(letters, &place))
}

/// Whether a part of a word is an ending, also with signs or digits behind it.
fn is_like(part: &str) -> bool {
    let is_behind = |letter: char| letter == '-' || letter.is_numeric();
    let before_a_line = part.split('-').next().unwrap_or_default();
    [part, before_a_line]
        .iter()
        .any(|part| is_an_ending(part) || is_an_ending(part.trim_end_matches(is_behind)))
}

/// Whether these are the four parts of the number of a computer.
fn is_a_number(parts: &[&str]) -> bool {
    let is_part = |part: &&str| part.len() <= 3 && part.parse::<u8>().is_ok();
    parts.iter().all(is_part)
}

/// Whether nothing touches a word that would make more of an address of it.
fn stands_alone(letters: &[Letter], place: &Range<usize>) -> bool {
    let touches = |letter: Option<&Letter>| {
        letter.is_some_and(|letter| matches!(letter.is, '/' | ':' | '@' | '?' | '#'))
    };
    let before = place.start.checked_sub(1).and_then(|at| letters.get(at));
    !touches(before) && !touches(letters.get(place.end))
}

/// Every "://" with the words that touch it.
fn behind_a_protocol(letters: &[Letter]) -> impl Iterator<Item = Range<usize>> {
    let signs = letters.windows(3).enumerate().filter(|(_, signs)| {
        let signs: [char; 3] = [signs[0].is, signs[1].is, signs[2].is];
        signs == [':', '/', '/']
    });
    signs.map(|(at, _)| {
        let is_near = |one: &&Letter| belongs_to_an_address(one.is);
        let before = letters[..at].iter().rev().take_while(is_near).count();
        let behind = letters[at + 3..].iter().take_while(is_near).count();
        letters[at - before].begins..letters[at + 2 + behind].ends
    })
}
