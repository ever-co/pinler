// SPDX-License-Identifier: Apache-2.0
//! The body of a file, and what it still needs for MDX to read the text of the article in it as text.

use std::ops::Range;

use crate::markdown::MdxMarks;
use crate::work::Work;

const PART_BREAK: &str = "\n\n";
/// What means something to MDX.
const MARKS: [char; 3] = ['{', '}', '<'];
/// The marks that can open code. A brace that closes nothing is text for MDX.
const OPENING_MARKS: [char; 2] = ['{', '<'];
/// A backslash can turn an address into text, and with it what is code behind it, so the text is read again. The rounds
/// are few and nearly always one.
const MAX_ROUNDS: usize = 5;

/// The text of an article with the mini-tool in its place.
pub(super) struct Body {
    text: String,
    /// Where the mini-tool stands. MDX has to read it as the component it is. Empty when there is none.
    tool: Range<usize>,
}

/// What has to go into a body, and at which byte.
struct Insertion {
    at: usize,
    text: &'static str,
}

impl Body {
    /// A body without a mini-tool.
    pub(super) fn new(text: &str) -> Self {
        let text = text.to_owned();
        Self { text, tool: 0..0 }
    }

    /// The mini-tool is a block of its own between the two parts of the text.
    pub(super) fn with_tool(before: &str, tool: &str, after: &str) -> Self {
        let mut body = Self::new(before);
        if !before.is_empty() {
            body.text.push_str(PART_BREAK);
        }
        let start = body.text.len();
        body.text.push_str(tool);
        body.tool = start..body.text.len();
        if !after.is_empty() {
            body.text.extend([PART_BREAK, after]);
        }
        body
    }

    pub(super) fn into_text(self) -> String {
        self.text
    }

    /// The same body with the text around the mini-tool changed.
    pub(super) fn changed(&self, change: impl Fn(&str) -> String) -> Self {
        let mut text = change(&self.text[..self.tool.start]);
        let start = text.len();
        text.push_str(&self.text[self.tool.clone()]);
        let tool = start..text.len();
        text.push_str(&change(&self.text[self.tool.end..]));
        Self { text, tool }
    }

    /// Whether MDX would read a mark in the text as code.
    pub(super) fn leaves_code(&self, work: &Work) -> bool {
        !self.missing(&OPENING_MARKS, false, work).is_empty()
    }

    /// The body with a backslash before every mark that MDX would read as code. What is still bare behind the last round
    /// gets its backslash even in code.
    pub(super) fn escaped(self, work: &Work) -> Self {
        let mut body = self;
        for _ in 0..MAX_ROUNDS {
            let missing = body.missing(&MARKS, false, work);
            if missing.is_empty() {
                return body;
            }
            body = body.with(&missing);
        }
        let missing = body.missing(&MARKS, true, work);
        body.with(&missing)
    }

    /// What has to stand before the marks in the text to make them text.
    fn missing(&self, marks: &[char], even_in_code: bool, work: &Work) -> Vec<Insertion> {
        let places = self.text.match_indices(marks).map(|(at, _)| at);
        let places: Vec<usize> = places.filter(|at| !self.tool.contains(at)).collect();
        if places.is_empty() {
            return Vec::new();
        }
        let read = MdxMarks::new(&self.text, work);
        let missing = places.into_iter().filter_map(|at| {
            // A space ends the address before the backslash, which would be a part of it otherwise.
            let (at, text) = match (is_escaped(&self.text, at), read.ends_address(at)) {
                (true, true) => (at - 1, " "),
                (true, false) => return None,
                (false, _) if !even_in_code && !read.reads(at) => return None,
                (false, true) => (at, " \\"),
                (false, false) => (at, "\\"),
            };
            Some(Insertion { at, text })
        });
        missing.collect()
    }

    fn with(&self, insertions: &[Insertion]) -> Self {
        let mut text = String::with_capacity(self.text.len() + insertions.len() * 2);
        let mut tool = self.tool.clone();
        let mut done = 0;
        for insertion in insertions {
            text.push_str(&self.text[done..insertion.at]);
            text.push_str(insertion.text);
            done = insertion.at;
            if insertion.at < self.tool.start {
                tool = tool.start + insertion.text.len()..tool.end + insertion.text.len();
            }
        }
        text.push_str(&self.text[done..]);
        Self { text, tool }
    }
}

/// Whether a backslash takes the meaning of the character at this byte away.
fn is_escaped(text: &str, at: usize) -> bool {
    let before = &text[..at];
    let backslashes = before.len() - before.trim_end_matches('\\').len();
    backslashes % 2 == 1
}
