// SPDX-License-Identifier: Apache-2.0
//! A short piece of an answer around the words that matter, cut at whole words, and where a text stands in an answer.

/// How many characters stand before and after the marked words.
const AROUND: usize = 90;

/// A piece of an answer in three parts; the middle one is what it is shown for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Excerpt {
    pub(crate) before: String,
    pub(crate) marked: String,
    pub(crate) after: String,
}

/// The piece around the characters from `start` up to before `end`. None when they are not in the text.
pub(crate) fn around(text: &str, start: usize, end: usize) -> Option<Excerpt> {
    let chars: Vec<char> = text.chars().collect();
    if start >= end || end > chars.len() {
        return None;
    }
    let from = start.saturating_sub(AROUND);
    let to = end.saturating_add(AROUND).min(chars.len());
    let mut before = one_line(&chars[from..start]);
    if from > 0 {
        before = format!("…{}", from_whole_word(&before));
    }
    let mut after = one_line(&chars[end..to]);
    if to < chars.len() {
        after = format!("{}…", to_whole_word(&after));
    }
    Some(Excerpt {
        before,
        marked: one_line(&chars[start..end]),
        after,
    })
}

/// The first characters of a text, as an excerpt with nothing marked.
pub(crate) fn beginning(text: &str) -> Excerpt {
    let chars: Vec<char> = text.chars().take(AROUND * 2 + 1).collect();
    let whole = chars.len() <= AROUND * 2;
    let shown = one_line(&chars[..chars.len().min(AROUND * 2)]);
    Excerpt {
        before: if whole {
            shown
        } else {
            format!("{}…", to_whole_word(&shown))
        },
        marked: String::new(),
        after: String::new(),
    }
}

/// Where a text first stands in an answer, in characters, small and large letters taken as the same.
pub(crate) fn place_of(text: &str, wanted: &str) -> Option<(usize, usize)> {
    let wanted: Vec<char> = wanted.trim().chars().map(small).collect();
    if wanted.is_empty() {
        return None;
    }
    let chars: Vec<char> = text.chars().map(small).collect();
    let start = chars
        .windows(wanted.len())
        .position(|some| some == wanted.as_slice())?;
    Some((start, start + wanted.len()))
}

/// The small letter of a character, one for one, so every place stays where it is in the stored text.
fn small(letter: char) -> char {
    let mut small = letter.to_lowercase();
    match (small.next(), small.next()) {
        (Some(one), None) => one,
        _ => letter,
    }
}

fn one_line(chars: &[char]) -> String {
    let mut line = String::with_capacity(chars.len());
    let mut space = false;
    for letter in chars {
        if letter.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            line.push(' ');
            space = false;
        }
        line.push(*letter);
    }
    if space {
        line.push(' ');
    }
    line
}

fn from_whole_word(text: &str) -> &str {
    text.split_once(' ').map_or(text, |(_, rest)| rest)
}

fn to_whole_word(text: &str) -> &str {
    text.rsplit_once(' ').map_or(text, |(kept, _)| kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excerpt_marks_the_passage_between_whole_words() {
        let text = format!(
            "{} Harbor Cafe is\n  loved. {}",
            "early words ".repeat(20),
            "later words ".repeat(20)
        );
        let start = text.find("Harbor").expect("there");
        let found = around(&text, start, start + 11).expect("an excerpt");
        assert_eq!(found.marked, "Harbor Cafe");
        assert!(
            found.before.starts_with("…early") || found.before.starts_with("…words"),
            "{found:?}"
        );
        assert!(found.before.ends_with("words "), "{found:?}");
        assert!(found.after.starts_with(" is loved. later"), "{found:?}");
        assert!(found.after.ends_with('…'), "{found:?}");
        assert_eq!(around("short", 0, 9), None, "not in the text");
        assert_eq!(around("short", 3, 3), None, "nothing to mark");
        let whole = around("Harbor Cafe is open", 0, 11).expect("an excerpt");
        assert_eq!(
            (whole.before.as_str(), whole.after.as_str()),
            ("", " is open")
        );
    }

    #[test]
    fn a_text_is_found_in_characters_whatever_its_letters() {
        assert_eq!(place_of("Müller und HARBOR café", "harbor"), Some((11, 17)));
        assert_eq!(place_of("これはハーバーです", "ハーバー"), Some((3, 7)));
        assert_eq!(
            place_of("İstanbul harbor", "harbor"),
            Some((9, 15)),
            "a letter without a single small one keeps its place"
        );
        assert_eq!(place_of("harbor", "cafe"), None);
        assert_eq!(place_of("harbor", "  "), None);
    }

    #[test]
    fn a_text_without_a_mark_shows_its_beginning() {
        assert_eq!(beginning("Two\nlines").before, "Two lines");
        let long = beginning(&"word ".repeat(100));
        assert!(long.before.ends_with("word…"), "{long:?}");
        assert_eq!(long.marked, "");
    }
}
