// SPDX-License-Identifier: Apache-2.0
//! Where a name or a domain stands in a cleaned answer, as whole words.
//!
//! Both sides are compared folded: small letters, accents taken off, wide forms made plain. A name is found where its
//! words follow one another in the text with at most a short mark between them, such as a space, a hyphen or a dot,
//! and never across a line. Words of scripts written without spaces (Chinese, Japanese, Korean, Thai and their
//! neighbours) have no boundary to wait for: a name in such a script is found anywhere inside a run of it, if it has
//! at least [`SHORTEST_UNSPACED`] characters. A domain is found as written, with no letter, digit or hyphen on
//! either side.

use ever_pinler_text_rules::characters::is_letter_or_number;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The fewest characters of a name in a script written without spaces, so one sign is never a name.
pub const SHORTEST_UNSPACED: usize = 2;

/// The longest mark between two words of a name, such as ` & ` in `Birch & Co`.
const LONGEST_JOIN: usize = 3;

/// A find, from its first character to after its last, in characters of the cleaned text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Find {
    /// The first character.
    pub start: usize,
    /// After the last character.
    pub end: usize,
}

/// Whether a character belongs to a script written without spaces between words.
pub fn unspaced(character: char) -> bool {
    matches!(u32::from(character),
        0x0E00..=0x0EFF      // Thai, Lao
        | 0x1000..=0x109F    // Myanmar
        | 0x1100..=0x11FF    // Hangul jamo
        | 0x1780..=0x17FF    // Khmer
        | 0x3040..=0x30FF    // Hiragana, Katakana
        | 0x3130..=0x318F    // Hangul compatibility jamo
        | 0x31F0..=0x31FF    // Katakana extensions
        | 0x3400..=0x4DBF    // Han extension A
        | 0x4E00..=0x9FFF    // Han
        | 0xAC00..=0xD7AF    // Hangul syllables
        | 0xF900..=0xFAFF    // Han compatibility
        | 0xFF66..=0xFF9F    // narrow Katakana
        | 0x20000..=0x2FA1F) // Han extensions
}

/// A text folded for comparing, with the cleaned place of each folded character.
struct Folded {
    chars: Vec<char>,
    places: Vec<usize>,
}

/// Folds a text: small letters without accents, plain forms; a script without spaces is kept as written.
fn fold(chars: &[char]) -> Folded {
    let mut folded = Folded {
        chars: Vec::new(),
        places: Vec::new(),
    };
    for (place, character) in chars.iter().enumerate() {
        if unspaced(*character) {
            folded.chars.push(*character);
            folded.places.push(place);
            continue;
        }
        let plain = character
            .nfkd()
            .filter(|part| !is_combining_mark(*part))
            .flat_map(char::to_lowercase);
        for part in plain {
            folded.chars.push(part);
            folded.places.push(place);
        }
    }
    folded
}

/// A run of letters and digits of one kind of script, in folded characters.
#[derive(Debug, Clone, Copy)]
struct Word {
    start: usize,
    end: usize,
    unspaced: bool,
}

/// The words of a folded text.
fn words(chars: &[char]) -> Vec<Word> {
    let mut found: Vec<Word> = Vec::new();
    let mut current: Option<Word> = None;
    for (place, character) in chars.iter().enumerate() {
        if is_combining_mark(*character) {
            if let Some(ref mut word) = current {
                word.end = place + 1;
            }
            continue;
        }
        if !is_letter_or_number(*character) {
            found.extend(current.take());
            continue;
        }
        let kind = unspaced(*character);
        match current {
            Some(ref mut word) if word.unspaced == kind => word.end = place + 1,
            _ => {
                found.extend(current.take());
                current = Some(Word {
                    start: place,
                    end: place + 1,
                    unspaced: kind,
                });
            }
        }
    }
    found.extend(current);
    found
}

/// Whether the folded characters between two words of a text can join two words of a name.
fn joins(between: &[char]) -> bool {
    between.len() <= LONGEST_JOIN && !between.contains(&'\n')
}

/// Where the words of a name start in the words of the text, from `first` on.
fn matches_at(
    text: &Folded,
    words: &[Word],
    first: usize,
    name: &[Vec<char>],
    name_words: &[Word],
) -> Option<Find> {
    let mut start = None;
    let mut end = 0;
    for (offset, (part, shape)) in name.iter().zip(name_words).enumerate() {
        let word = words.get(first + offset)?;
        let held = &text.chars[word.start..word.end];
        let last = offset + 1 == name.len();
        let (from, to) = if shape.unspaced && word.unspaced {
            let lone = name.len() == 1;
            let at = if offset == 0 && lone {
                None
            } else if offset == 0 {
                held.ends_with(part).then(|| held.len() - part.len())
            } else if last {
                held.starts_with(part).then_some(0)
            } else {
                (held == part.as_slice()).then_some(0)
            };
            let at = at?;
            (word.start + at, word.start + at + part.len())
        } else if held == part.as_slice() {
            (word.start, word.end)
        } else {
            return None;
        };
        if start.is_some() && !joins(&text.chars[end..from]) {
            return None;
        }
        start.get_or_insert(from);
        end = to;
    }
    start.map(|start| Find { start, end })
}

/// Every place of a name made of one word of a script without spaces.
fn unspaced_finds(text: &Folded, words: &[Word], part: &[char]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for word in words.iter().filter(|word| word.unspaced) {
        let held = &text.chars[word.start..word.end];
        let mut from = 0;
        while from + part.len() <= held.len() {
            if held[from..].starts_with(part) {
                found.push((word.start + from, word.start + from + part.len()));
                from += part.len();
            } else {
                from += 1;
            }
        }
    }
    found
}

/// The cleaned places of a folded range.
fn cleaned(text: &Folded, start: usize, end: usize) -> Find {
    let first = text.places.get(start).copied().unwrap_or_default();
    let last = end
        .checked_sub(1)
        .and_then(|place| text.places.get(place))
        .map_or(first, |place| place + 1);
    Find {
        start: first,
        end: last,
    }
}

/// Every place where a name stands as whole words in a cleaned text.
pub fn name_finds(text: &[char], name: &str) -> Vec<Find> {
    let folded = fold(text);
    let text_words = words(&folded.chars);
    let name_chars: Vec<char> = name.chars().collect();
    let name_folded = fold(&name_chars);
    let name_words = words(&name_folded.chars);
    let parts: Vec<Vec<char>> = name_words
        .iter()
        .map(|word| name_folded.chars[word.start..word.end].to_vec())
        .collect();
    let lone_unspaced = parts.len() == 1 && name_words.first().is_some_and(|word| word.unspaced);
    if lone_unspaced {
        let part = &parts[0];
        if part.len() < SHORTEST_UNSPACED {
            return Vec::new();
        }
        return unspaced_finds(&folded, &text_words, part)
            .into_iter()
            .map(|(start, end)| cleaned(&folded, start, end))
            .collect();
    }
    if parts.is_empty() {
        return Vec::new();
    }
    (0..text_words.len())
        .filter_map(|first| matches_at(&folded, &text_words, first, &parts, &name_words))
        .map(|find| cleaned(&folded, find.start, find.end))
        .collect()
}

/// Whether a folded character may stand inside a domain, so a domain beside it is part of a longer one.
fn domain_character(character: char) -> bool {
    is_letter_or_number(character) || character == '-'
}

/// Every place where a domain stands as written in a cleaned text.
pub fn domain_finds(text: &[char], domain: &str) -> Vec<Find> {
    let folded = fold(text);
    let domain: Vec<char> = fold(&domain.trim().chars().collect::<Vec<_>>()).chars;
    if domain.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut from = 0;
    while from + domain.len() <= folded.chars.len() {
        let end = from + domain.len();
        let same = folded.chars[from..end] == domain[..];
        let before = from
            .checked_sub(1)
            .and_then(|place| folded.chars.get(place))
            .is_some_and(|character| domain_character(*character));
        let after = folded
            .chars
            .get(end)
            .is_some_and(|character| domain_character(*character));
        if same && !before && !after {
            found.push(cleaned(&folded, from, end));
            from = end;
        } else {
            from += 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, name: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        name_finds(&chars, name)
            .into_iter()
            .map(|find| chars[find.start..find.end].iter().collect())
            .collect()
    }

    #[test]
    fn a_name_stands_only_as_whole_words() {
        assert_eq!(
            found("Try ACME Booking or acme-booking.", "Acme Booking"),
            ["ACME Booking", "acme-booking"]
        );
        assert_eq!(found("Acmes and acme.", "Acme"), ["acme"]);
        assert_eq!(found("Crème Brûlée Café", "creme brulee"), ["Crème Brûlée"]);
        assert_eq!(found("Acme\nBooking", "Acme Booking"), Vec::<String>::new());
    }

    #[test]
    fn a_name_in_a_script_without_spaces_is_found_inside_a_run() {
        assert_eq!(
            found("サロン予約ならアクメ予約が便利です", "アクメ予約"),
            ["アクメ予約"]
        );
        assert_eq!(found("推荐阿克米和桦木", "阿克米"), ["阿克米"]);
        assert_eq!(found("아크메는 좋아요", "아크메"), ["아크메"]);
        assert_eq!(found("Acme予約が便利", "Acme"), ["Acme"]);
        assert_eq!(found("一个字", "字"), Vec::<String>::new());
    }

    #[test]
    fn a_domain_stands_with_nothing_of_a_longer_one_beside_it() {
        let chars: Vec<char> = "Visit www.acme.test/x, not notacme.test or acme.testing."
            .chars()
            .collect();
        let finds = domain_finds(&chars, "acme.test");
        let shown: Vec<String> = finds
            .iter()
            .map(|find| chars[find.start..find.end].iter().collect())
            .collect();
        assert_eq!(shown, ["acme.test"]);
    }
}
