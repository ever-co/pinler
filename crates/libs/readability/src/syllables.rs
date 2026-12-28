// SPDX-License-Identifier: Apache-2.0
//! Counts the syllables of English words by their spelling.

use unicode_normalization::UnicodeNormalization;

/// The syllables of a word, at least one: groups of vowels, without silent endings, with the pairs of vowels that split.
/// The parts of a word with hyphens count apart.
#[must_use]
pub fn count_syllables(word: &str) -> usize {
    let total: usize = word.split('-').map(of_part).sum();
    total.max(1)
}

/// Three syllables or more, not counting those a word has only by -es, -ed or -ing.
pub(crate) fn is_complex(word: &str) -> bool {
    if count_syllables(word) < 3 {
        return false;
    }
    let word = word.to_lowercase();
    let stem = ["es", "ed", "ing"]
        .into_iter()
        .find_map(|ending| word.strip_suffix(ending));
    stem.is_none_or(|stem| count_syllables(stem) >= 3)
}

fn of_part(part: &str) -> usize {
    let letters = plain_letters(part);
    if letters.is_empty() {
        return 0;
    }
    let stem = without_silent_ending(&letters);
    let stem = stem.strip_prefix('y').unwrap_or(stem);
    let voiced = vowel_groups(stem) + split_pairs(stem);
    voiced.saturating_sub(silent_middle_e(&letters)).max(1)
}

/// The letters a to z of a word, without accents.
fn plain_letters(part: &str) -> String {
    let is_accent = |sign: &char| ('\u{300}'..='\u{36f}').contains(sign);
    let without_accents: String = part.nfd().filter(|sign| !is_accent(sign)).collect();
    let letters = without_accents.to_lowercase();
    letters.chars().filter(char::is_ascii_lowercase).collect()
}

fn is_vowel(letter: u8) -> bool {
    b"aeiouy".contains(&letter)
}

fn ends_after(word: &str, ending: &str, is_before: impl Fn(u8) -> bool) -> bool {
    let before = word
        .strip_suffix(ending)
        .and_then(|word| word.bytes().last());
    before.is_some_and(is_before)
}

fn without_silent_ending(word: &str) -> &str {
    if word.len() <= 2 {
        return word;
    }
    // A consonant before -le, -les or -led keeps the ending voiced: table, tables, settled.
    let is_consonant = |letter| !is_vowel(letter);
    if ["le", "les", "led"]
        .into_iter()
        .any(|ending| ends_after(word, ending, is_consonant))
    {
        return word;
    }
    // -ed is a syllable of its own only after t or d: wanted, needed, but jumped, played.
    if let Some(stem) = word.strip_suffix("ed") {
        return if stem.ends_with(['t', 'd']) {
            word
        } else {
            stem
        };
    }
    // -es is a syllable of its own after a vowel or a hissing sound: goes, boxes, places, pages.
    if let Some(stem) = word.strip_suffix("es") {
        let is_voiced = stem
            .bytes()
            .last()
            .is_some_and(|letter| b"aeiouysxzcgh".contains(&letter));
        return if is_voiced { word } else { stem };
    }
    if word.ends_with("ee") {
        return word;
    }
    word.strip_suffix('e').unwrap_or(word)
}

fn vowel_groups(stem: &str) -> usize {
    let groups = stem.split(|letter: char| !"aeiouy".contains(letter));
    groups.filter(|group| !group.is_empty()).count()
}

/// Pairs of vowels that are two syllables: seeing, area, radio, usual.
fn split_pairs(stem: &str) -> usize {
    let letters = stem.as_bytes();
    let is_split = |three: &&[u8]| match three {
        [before, b'i', after] => b"bdfkmprvwz".contains(before) && b"aou".contains(after),
        [before, b'u', b'a'] => b"bcdfhjklmnprstvwxz".contains(before),
        _ => false,
    };
    let ing_after_vowel = ends_after(stem, "ing", is_vowel);
    let final_ea = stem.len() > 3 && stem.ends_with("ea");
    letters.windows(3).filter(is_split).count()
        + usize::from(ing_after_vowel)
        + usize::from(final_ea)
}

/// A silent e before an ending still looks like a vowel of its own: lovely, careful, statement.
fn silent_middle_e(letters: &str) -> usize {
    let is_consonant = |letter| !is_vowel(letter);
    let before_ending = ["ely", "eful", "efully", "eless", "elessly", "eness"];
    let before_ending = before_ending
        .into_iter()
        .any(|end| ends_after(letters, end, is_consonant));
    let is_not_l = |letter| !is_vowel(letter) && letter != b'l';
    let before_ment = ["ement", "ements"]
        .into_iter()
        .any(|end| ends_after(letters, end, is_not_l));
    usize::from(before_ending) + usize::from(before_ment)
}
