// SPDX-License-Identifier: Apache-2.0
//! Reads the ideas in the answer of a model. It is asked for JSON; one that writes a list instead is read line by line.

use std::collections::HashSet;
use std::sync::LazyLock;

use ever_pinler_text_rules::characters::{is_space, trim};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

/// A longer text is no title and no description.
const LONGEST: usize = 300;

#[expect(clippy::expect_used, reason = "patterns written in the code")]
static LIST_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[-*•]|[0-9]+[.)])").expect("a pattern"));

/// How long a text should be, in characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = LengthRange)]
pub(crate) struct Range {
    pub(crate) min: usize,
    pub(crate) max: usize,
}

/// A text a model wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = WritingIdea)]
pub(crate) struct Idea {
    text: String,
    length: usize,
    /// True when the length is inside the recommended range.
    fits: bool,
}

/// The first `most` ideas of an answer, each once.
pub(crate) fn read(answer: &str, most: usize, range: Range) -> Vec<Idea> {
    let mut seen = HashSet::new();
    let ideas = written(answer).into_iter().map(|line| unmarked(&line));
    let ideas = ideas.filter_map(|text| {
        let length = text.encode_utf16().count();
        let is_usable = (1..=LONGEST).contains(&length) && seen.insert(text.to_lowercase());
        let fits = (range.min..=range.max).contains(&length);
        is_usable.then_some(Idea { text, length, fits })
    });
    ideas.take(most).collect()
}

/// The list `ideas` of the object in the answer, or its lines.
fn written(answer: &str) -> Vec<String> {
    let listed = object(answer).and_then(|mut object| match object.get_mut("ideas") {
        Some(Value::Array(ideas)) => Some(std::mem::take(ideas)),
        _ => None,
    });
    let Some(listed) = listed else {
        return answer.split('\n').map(str::to_owned).collect();
    };
    let texts = listed.into_iter().filter_map(|idea| match idea {
        Value::String(text) => Some(text),
        _ => None,
    });
    texts.collect()
}

/// The object from the first opening brace to the last closing one, whatever the model wrote around it.
fn object(answer: &str) -> Option<Value> {
    let (_, from_the_first) = answer.split_once('{')?;
    let (inside, _) = from_the_first.rsplit_once('}')?;
    serde_json::from_str(&format!("{{{inside}}}")).ok()
}

/// A line without its list mark, its quotes and its double spaces.
fn unmarked(line: &str) -> String {
    let begun = line.trim_start_matches(is_space);
    let text = match LIST_MARK.find(begun) {
        Some(mark) => begun[mark.end()..].trim_start_matches(is_space),
        None => line,
    };
    let text = text.trim_start_matches(['"', '\'', '“']);
    let text = trim(text.trim_end_matches(['"', '\'', '”']));
    let words = text.split(is_space).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANGE: Range = Range { min: 5, max: 10 };

    fn texts(answer: &str) -> Vec<String> {
        let ideas = read(answer, 8, RANGE).into_iter();
        ideas.map(|idea| idea.text).collect()
    }

    #[test]
    fn an_object_is_read_with_whatever_stands_around_it() {
        let answer =
            "Here you go:\n```json\n{\"ideas\": [\"One\", 2, \"Two  words\\n\", null]}\n```";
        assert_eq!(texts(answer), ["One", "Two words"]);
    }

    #[test]
    fn an_answer_that_is_no_object_is_read_line_by_line() {
        let answer =
            "1. First\n 2) \"Second\"\n- 'Third'\n* “Fourth”\n•Fifth\n\n   \n10 sixths\r\n";
        let expected = ["First", "Second", "Third", "Fourth", "Fifth", "10 sixths"];
        assert_eq!(texts(answer), expected);
        assert_eq!(
            texts("{\"titles\": [\"One\"]}"),
            ["{\"titles\": [\"One\"]}"]
        );
        assert_eq!(texts("{ no object }"), ["{ no object }"]);
        assert_eq!(texts("}{"), ["}{"]);
    }

    #[test]
    fn quotes_go_only_at_the_very_ends() {
        assert_eq!(texts("\"\"Say \"yes\" now\"'"), ["Say \"yes\" now"]);
        assert_eq!(texts(" \"Kept"), ["\"Kept"], "a space stands before it");
        assert_eq!(texts("- 1. Two marks"), ["1. Two marks"]);
        assert_eq!(texts("\"\"\n-\n''"), [""; 0]);
    }

    #[test]
    fn an_idea_counts_once_and_never_over_300_characters() {
        assert_eq!(texts("Same\nsame\nSAME \nOther"), ["Same", "Other"]);
        let (long, longer) = ("é".repeat(300), "😀".repeat(151));
        assert_eq!(texts(&format!("{long}\n{longer}")), [long]);
    }

    #[test]
    fn the_first_ideas_are_kept_with_their_length() {
        let ideas = read("Four\nFives\nTen signs.\nEleven sign\nLast", 4, RANGE);
        let fits: Vec<_> = ideas.iter().map(|idea| (idea.length, idea.fits)).collect();
        assert_eq!(fits, [(4, false), (5, true), (10, true), (11, false)]);
        assert_eq!(read("😀😀😀", 1, RANGE)[0].length, 6);
    }
}
