// SPDX-License-Identifier: Apache-2.0
//! The rules of prompts: their text, their tags, a paste of many lines with what was left out and why, and which prompts
//! are asked under the cap of a plan, and whether a prompt names the brand.

use std::collections::{BTreeSet, HashSet};

use ever_pinler_answer_text::keys::holds_name;
use ever_pinler_core::problem::Problem;
use ever_pinler_text_rules::words::text_key;
use uuid::Uuid;

/// The longest prompt, in characters, as the old app kept its buyer questions.
pub(crate) const LONGEST_PROMPT: usize = 300;
/// The most lines one paste reads.
pub(crate) const MOST_LINES: usize = 1_000;
/// The most tags of one prompt.
pub(crate) const MOST_TAGS: usize = 10;
/// The longest tag, in characters.
pub(crate) const LONGEST_TAG: usize = 60;

const TOO_LONG: &str = "Keep each question between 1 and 300 characters.";
const TOO_MANY_LINES: &str = "Paste at most 1,000 lines at once.";
const TOO_MANY_TAGS: &str = "Give a prompt at most 10 tags.";
const TAG_TOO_LONG: &str = "Keep each tag between 1 and 60 characters.";
const ALREADY_SAVED: &str = "This project already has this prompt.";

/// Why a pasted line was not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Skip {
    /// Nothing but spaces.
    Empty,
    /// The same prompt is saved or stands on a line above.
    Repeat,
    /// Longer than [`LONGEST_PROMPT`].
    TooLong,
    /// The project asks as many prompts as its plan allows.
    OverCap,
}

impl Skip {
    /// The name in the answer of the API.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Repeat => "repeat",
            Self::TooLong => "too_long",
            Self::OverCap => "over_cap",
        }
    }

    /// What a person reads.
    pub(crate) fn sentence(self, cap: u32) -> String {
        match self {
            Self::Empty => "The line is empty.".to_owned(),
            Self::Repeat => {
                "The same prompt is saved already or stands on a line above.".to_owned()
            }
            Self::TooLong => TOO_LONG.to_owned(),
            Self::OverCap => format!("The plan asks at most {cap} prompts per project."),
        }
    }
}

/// A line that becomes a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    /// Counted from 1.
    pub(crate) line: usize,
    pub(crate) text: String,
    pub(crate) key: String,
}

/// A line that does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Skipped {
    /// Counted from 1.
    pub(crate) line: usize,
    pub(crate) text: String,
    pub(crate) why: Skip,
}

/// What a paste keeps and leaves out, line by line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Pasted {
    pub(crate) kept: Vec<Kept>,
    pub(crate) skipped: Vec<Skipped>,
}

/// A prompt as it is kept: its words with one space between them.
pub(crate) fn prompt_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text and key of one prompt a person writes.
pub(crate) fn written(text: &str) -> Result<(String, String), Problem> {
    let text = prompt_text(text);
    let key = text_key(&text);
    if key.is_empty() || text.chars().count() > LONGEST_PROMPT {
        return Err(Problem::bad_request(TOO_LONG));
    }
    Ok((text, key))
}

/// The sentence when a prompt is saved already.
pub(crate) fn already_saved() -> Problem {
    Problem::conflict("prompt_saved", ALREADY_SAVED)
}

/// Reads a paste: one prompt a line, with the keys of the prompts saved already and the room left under the cap. A line
/// that is empty, too long or a repeat is left out first; then the lines past the room.
pub(crate) fn paste(text: &str, saved: &HashSet<String>, room: usize) -> Result<Pasted, Problem> {
    let lines: Vec<&str> = text.lines().collect();
    let trailing = lines
        .iter()
        .rev()
        .take_while(|line| line.trim().is_empty())
        .count();
    let lines = &lines[..lines.len() - trailing];
    if lines.len() > MOST_LINES {
        return Err(Problem::bad_request(TOO_MANY_LINES));
    }
    let mut pasted = Pasted::default();
    let mut seen: HashSet<String> = HashSet::new();
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        let text = prompt_text(line);
        let key = text_key(&text);
        let why = if key.is_empty() {
            Some(Skip::Empty)
        } else if text.chars().count() > LONGEST_PROMPT {
            Some(Skip::TooLong)
        } else if saved.contains(&key) || seen.contains(&key) {
            Some(Skip::Repeat)
        } else if pasted.kept.len() >= room {
            Some(Skip::OverCap)
        } else {
            None
        };
        if let Some(why) = why {
            pasted.skipped.push(Skipped {
                line: number,
                text,
                why,
            });
            continue;
        }
        seen.insert(key.clone());
        pasted.kept.push(Kept {
            line: number,
            text,
            key,
        });
    }
    Ok(pasted)
}

/// The tags of a prompt: trimmed, each once, in order of the alphabet.
pub(crate) fn tags(written: &[String]) -> Result<Vec<String>, Problem> {
    let mut kept = BTreeSet::new();
    for tag in written {
        let tag = prompt_text(tag);
        let length = tag.chars().count();
        if length == 0 || length > LONGEST_TAG {
            return Err(Problem::bad_request(TAG_TOO_LONG));
        }
        kept.insert(tag);
    }
    if kept.len() > MOST_TAGS {
        return Err(Problem::bad_request(TOO_MANY_TAGS));
    }
    Ok(kept.into_iter().collect())
}

/// A prompt as the cap sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) id: Uuid,
    pub(crate) enabled: bool,
}

/// The prompts that are asked: those that are on, the oldest first, up to the cap. The list comes oldest first, so a
/// plan with a lower cap keeps asking the prompts it asked longest.
pub(crate) fn asked(oldest_first: &[Standing], cap: u32) -> HashSet<Uuid> {
    let cap = usize::try_from(cap).unwrap_or(usize::MAX);
    let on = oldest_first.iter().filter(|prompt| prompt.enabled);
    on.take(cap).map(|prompt| prompt.id).collect()
}

/// The room left under the cap for prompts that are on.
pub(crate) fn room(oldest_first: &[Standing], cap: u32) -> usize {
    let cap = usize::try_from(cap).unwrap_or(usize::MAX);
    let on = oldest_first.iter().filter(|prompt| prompt.enabled).count();
    cap.saturating_sub(on)
}

/// Whether a prompt names the brand: one of its names stands in the text as whole words, whatever the case or marks.
pub(crate) fn names_brand(text: &str, names: &[String]) -> bool {
    names.iter().any(|name| holds_name(text, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_names_the_brand_by_any_of_its_names_as_whole_words() {
        let names = ["Acme Booking".to_owned(), "Acmé".to_owned()];
        assert!(names_brand("Is ACME booking good for salons?", &names));
        assert!(names_brand("acme or another app?", &names));
        assert!(!names_brand("Which acmes book salons?", &names));
        assert!(!names_brand("Best salon booking app", &[]));
    }

    fn lines(count: usize) -> Vec<String> {
        (1..=count)
            .map(|n| format!("best salon booking app number {n}"))
            .collect()
    }

    #[test]
    fn a_paste_of_120_lines_with_7_bad_ones_keeps_113_and_names_the_7() {
        let mut pasted = lines(113);
        pasted.insert(5, String::new());
        pasted.insert(9, "   ".to_owned());
        pasted.insert(20, "x".repeat(301));
        pasted.insert(30, "Best salon booking app number 1?".to_owned());
        pasted.insert(40, "best salon booking app number 2 2025".to_owned());
        pasted.insert(50, "already saved prompt".to_owned());
        pasted.insert(60, "ALREADY saved, prompt".to_owned());
        assert_eq!(pasted.len(), 120);
        let saved = HashSet::from([text_key("Already saved prompt")]);
        let read = paste(&pasted.join("\n"), &saved, 200).expect("a paste");
        assert_eq!(read.kept.len(), 113);
        let named: Vec<(usize, Skip)> = read
            .skipped
            .iter()
            .map(|line| (line.line, line.why))
            .collect();
        let expected = [
            (6, Skip::Empty),
            (10, Skip::Empty),
            (21, Skip::TooLong),
            (31, Skip::Repeat),
            (41, Skip::Repeat),
            (51, Skip::Repeat),
            (61, Skip::Repeat),
        ];
        assert_eq!(named, expected);
        assert_eq!(read.kept[0].text, "best salon booking app number 1");
    }

    #[test]
    fn the_lines_past_the_room_are_over_the_cap() {
        let read = paste(&lines(5).join("\r\n"), &HashSet::new(), 3).expect("a paste");
        assert_eq!(read.kept.len(), 3);
        let over: Vec<usize> = read.skipped.iter().map(|line| line.line).collect();
        assert_eq!(over, [4, 5]);
        assert!(read.skipped.iter().all(|line| line.why == Skip::OverCap));
        assert_eq!(
            Skip::OverCap.sentence(3),
            "The plan asks at most 3 prompts per project."
        );
        let trailing = paste("one prompt\n\n\n", &HashSet::new(), 3).expect("a paste");
        assert!(
            trailing.skipped.is_empty(),
            "empty lines at the end are no lines"
        );
        assert!(paste(&lines(1_001).join("\n"), &HashSet::new(), 2_000).is_err());
    }

    #[test]
    fn after_a_lower_cap_the_oldest_prompts_that_are_on_keep_being_asked() {
        let ids: Vec<Uuid> = (1..=5).map(Uuid::from_u128).collect();
        let standing: Vec<Standing> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| Standing {
                id: *id,
                enabled: index != 1,
            })
            .collect();
        let kept = asked(&standing, 2);
        assert_eq!(
            kept,
            HashSet::from([ids[0], ids[2]]),
            "the second is off, so the third runs"
        );
        assert_eq!(room(&standing, 2), 0);
        assert_eq!(room(&standing, 6), 2);
    }

    #[test]
    fn a_written_prompt_and_its_tags_hold() {
        let (text, key) = written("  Best   salon app 2026?  ").expect("a prompt");
        assert_eq!(
            (text.as_str(), key.as_str()),
            ("Best salon app 2026?", "best salon app")
        );
        assert!(written(" ").is_err());
        assert!(written(&"y".repeat(301)).is_err());
        let kept = tags(&[
            "pricing".to_owned(),
            " Pricing ".to_owned(),
            "brand".to_owned(),
        ])
        .expect("tags");
        assert_eq!(kept, ["Pricing", "brand", "pricing"]);
        assert!(tags(&[String::new()]).is_err());
        let many: Vec<String> = (0..11).map(|n| format!("tag {n}")).collect();
        assert!(tags(&many).is_err());
    }
}
