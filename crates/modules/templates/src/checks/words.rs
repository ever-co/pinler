// SPDX-License-Identifier: Apache-2.0
//! Counting: words, sentences, capitals, and the name that is nearly the same.

use ever_pinler_text_rules::characters::is_letter_or_number;

/// What ends a sentence, unless a short form such as `e.g.` does.
const ENDS: [char; 4] = ['.', '!', '?', '…'];

/// The words of a text as they are written. An apostrophe or a hyphen inside a word belongs to it.
pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| {
        !is_letter_or_number(character) && !matches!(character, '\'' | '’' | '-')
    })
    .map(|word| word.trim_matches(['\'', '’', '-']))
    .filter(|word| !word.is_empty())
}

/// How many sentences of a line have more words than this.
pub(super) fn longer_than(most: usize, line: &str, short_forms: &[String]) -> usize {
    let mut long = 0;
    let mut in_this = 0;
    for part in line.split_whitespace() {
        in_this += words(part).count();
        let bare = part.trim_end_matches(['"', '\'', '”', '“', '’', '»', ')', ']']);
        if bare.ends_with(ENDS) && !is_short_form(bare, short_forms) {
            long += usize::from(in_this > most);
            in_this = 0;
        }
    }
    long + usize::from(in_this > most)
}

fn is_short_form(part: &str, short_forms: &[String]) -> bool {
    let part = part.trim_start_matches(['(', '"', '„', '“', '\'', '[', '«']);
    // `z. B.` is written in two parts, and the second one is its end.
    short_forms.iter().any(|form| {
        form.split_whitespace()
            .any(|written| written.eq_ignore_ascii_case(part))
    })
}

/// How many words are written in capitals only. Shorter ones may be short forms.
pub(super) fn in_capitals(text: &str, letters: usize) -> usize {
    words(text)
        .filter(|word| {
            is_in_capitals(word)
                && word.chars().filter(|one| one.is_alphabetic()).count() >= letters
        })
        .count()
}

fn is_in_capitals(word: &str) -> bool {
    word.chars().any(char::is_uppercase) && !word.chars().any(char::is_lowercase)
}

/// How often one of these words stands in a text. One the list has with a capital is looked for only so: the German `Sie`
/// is the reader and `sie` is somebody else.
pub(super) fn count_of(list: &[String], text: &str) -> usize {
    let is_one = |word: &&str| {
        // `US` is a country and not us.
        let shouts = word.chars().count() > 1 && is_in_capitals(word);
        list.iter().any(|one| one == word) || !shouts && list.contains(&word.to_lowercase())
    };
    words(text).filter(is_one).count()
}

/// The name that is nearly the same as this one, when there is one.
pub(super) fn nearest<'a>(name: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let name = name.to_lowercase();
    let most = (name.chars().count() / 3).max(1);
    names
        .map(|one| (changes(&name, one), one))
        .filter(|(changes, _)| *changes <= most)
        .min()
        .map(|(_, one)| one)
}

/// How many letters have to be put in, taken out or exchanged to make one name of the other. The names are short.
fn changes(one: &str, other: &str) -> usize {
    let other: Vec<char> = other.chars().collect();
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (index, letter) in one.chars().enumerate() {
        let mut above_left = index;
        let mut left = index + 1;
        for (cell, theirs) in row.iter_mut().skip(1).zip(&other) {
            let exchanged = above_left + usize::from(letter != *theirs);
            above_left = *cell;
            left = exchanged.min(left + 1).min(above_left + 1);
            *cell = left;
        }
        if let Some(first) = row.first_mut() {
            *first = index + 1;
        }
    }
    row.last().copied().unwrap_or_default()
}
