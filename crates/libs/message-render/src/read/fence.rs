// SPDX-License-Identifier: Apache-2.0
//! Reads the lines that begin with `:::`. They stand for what Markdown has no sign for: a button, a picture, empty space,
//! columns, and a place for sentences written for one person.

use ever_pinler_templates_api::{Content, PersonalPlace, PictureId};
use uuid::Uuid;

use super::fault::{Fault, fault};
use super::line::Lines;
use super::markdown::words_of;
use super::part::{CLOSES, Held, Markdown, OPENS};
use super::token::Value;

/// How such a line begins.
pub(super) const FENCE: &str = ":::";

/// What a line with `:::` says.
#[derive(Debug)]
pub(super) enum Fence {
    /// A block of its own.
    Block(Content),
    /// Columns begin.
    Columns,
    /// The next column begins.
    Next,
    /// A place for one person begins. Its other text follows.
    Personal(PersonalPlace),
    /// What began before ends.
    End,
}

/// A stretch of a text: Markdown, or one line with `:::`.
pub(super) enum Stretch {
    Markdown(Markdown),
    Fence(Markdown),
}

/// Splits a text at the lines that begin with `:::`.
pub(super) fn stretches_of(text: &Markdown) -> Vec<Stretch> {
    let mut stretches = Vec::new();
    let mut open = Markdown::default();
    for (line, number) in text.text.split('\n').zip(&text.lines) {
        if line.trim_start().starts_with(FENCE) {
            stretches.push(Stretch::Markdown(std::mem::take(&mut open)));
            stretches.push(Stretch::Fence(Markdown {
                text: line.trim().to_owned(),
                lines: vec![*number],
            }));
            continue;
        }
        if !open.lines.is_empty() {
            open.text.push('\n');
        }
        open.text.push_str(line);
        open.lines.push(*number);
    }
    stretches.push(Stretch::Markdown(open));
    stretches.retain(|one| !matches!(one, Stretch::Markdown(text) if text.is_blank()));
    stretches
}

/// What such a line says, or what is wrong with it.
///
/// `in_all` counts the lines and signs of the whole text.
pub(super) fn fence_of(
    text: &Markdown,
    held: &[Held],
    in_all: &mut usize,
) -> Result<Fence, Vec<Fault>> {
    let number = text.lines.first().copied().unwrap_or(1);
    let wrong = |sentence: &str| vec![fault(number, sentence)];
    let rest = text.text.trim_start_matches(':').trim();
    let (word, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let reading = Reading { held, number };
    match (word, rest.trim()) {
        ("button", rest) => reading.button(rest, in_all).map(Fence::Block),
        ("picture", rest) => reading.picture(rest).map(Fence::Block),
        ("space", rest) => {
            let height = rest.parse().map_err(|_| {
                wrong("must say how many pixels high its space is, as in ::: space 24")
            })?;
            Ok(Fence::Block(Content::Space { height }))
        }
        ("personal", rest) => reading.personal(rest).map(Fence::Personal),
        ("columns", "") => Ok(Fence::Columns),
        ("next", "") => Ok(Fence::Next),
        ("end", "") => Ok(Fence::End),
        ("only", _) => Err(wrong(
            "must have what shows only sometimes between {% if field %} and {% endif %}",
        )),
        _ => Err(wrong(
            "begins with ::: and nothing known here follows. Write button, picture, space, columns, next, personal or end behind it.",
        )),
    }
}

struct Reading<'a> {
    held: &'a [Held],
    number: usize,
}

impl Reading<'_> {
    fn wrong(&self, sentence: &str) -> Vec<Fault> {
        vec![fault(self.number, sentence)]
    }

    /// `https://example.com/start | Start now`
    fn button(&self, rest: &str, in_all: &mut usize) -> Result<Content, Vec<Fault>> {
        let (address, label) = cell_of(rest);
        let label = label.ok_or_else(|| {
            self.wrong("must say where its button leads and what stands on it, as in ::: button https://example.com/start | Start now")
        })?;
        let text = Markdown {
            text: label.trim().to_owned(),
            lines: vec![self.number],
        };
        let mut lines = Lines::new(&text, self.held);
        let to = lines.link_to(&unescaped(address), None, self.number);
        let line = words_of(&text, in_all, &mut lines);
        match to {
            Some(to) if lines.faults.is_empty() => Ok(Content::Button { line, to }),
            _ => Err(lines.faults),
        }
    }

    /// `01890c5a-… | Two people at a counter | https://example.com`
    fn picture(&self, rest: &str) -> Result<Content, Vec<Fault>> {
        let mut cells = cells_of(rest).into_iter();
        let picture = cells.next().unwrap_or_default();
        let words = cells.next().unwrap_or_default();
        let to = cells.next();
        let picture = Uuid::parse_str(picture).ok().filter(|_| cells.len() == 0);
        let picture = picture.ok_or_else(|| {
            self.wrong("must name its picture and say what it shows, as in ::: picture 01890c5a-7d2e-7b1c-9f00-000000000001 | Two people at a counter")
        })?;
        let words = self.plain(words)?;
        let nothing = Markdown::default();
        let mut lines = Lines::new(&nothing, self.held);
        let to = to.and_then(|to| lines.link_to(&unescaped(to), None, self.number));
        if !lines.faults.is_empty() {
            return Err(lines.faults);
        }
        let picture = PictureId(picture);
        Ok(Content::Picture { picture, words, to })
    }

    /// `opening | why this fits their work | 2`
    fn personal(&self, rest: &str) -> Result<PersonalPlace, Vec<Fault>> {
        let cells = cells_of(rest);
        let read = match cells.as_slice() {
            [place, about, sentences] => sentences.parse().ok().map(|most| (*place, *about, most)),
            _ => None,
        };
        let (place, about, sentences) = read.ok_or_else(|| {
            self.wrong("must name its place, what the sentences are about and how many there are at most, as in ::: personal opening | why this fits their work | 2")
        })?;
        Ok(PersonalPlace {
            place: self.plain(place)?,
            about: self.plain(about)?,
            sentences,
            otherwise: Vec::new(),
        })
    }

    /// Words that hold no field and no condition.
    fn plain(&self, cell: &str) -> Result<String, Vec<Fault>> {
        let mut words = String::new();
        let mut rest = cell;
        while let Some((before, mark)) = rest.split_once(OPENS) {
            words.push_str(&unescaped(before));
            let (number, after) = mark.split_once(CLOSES).unwrap_or((mark, ""));
            let held = number.parse().ok().and_then(|at: usize| self.held.get(at));
            let Some(Held::Value(Value::Said(said))) = held else {
                return Err(self.wrong("must have plain words there, without a field"));
            };
            words.push_str(said);
            rest = after;
        }
        words.push_str(&unescaped(rest));
        Ok(words)
    }
}

/// The text up to the first `|` that is none of its words, and what follows it.
fn cell_of(text: &str) -> (&str, Option<&str>) {
    let mut is_escaped = false;
    for (index, letter) in text.char_indices() {
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '|' => return (text[..index].trim(), Some(&text[index + 1..])),
            _ => {}
        }
    }
    (text.trim(), None)
}

fn cells_of(text: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut rest = Some(text);
    while let Some(text) = rest {
        let (cell, after) = cell_of(text);
        cells.push(cell);
        rest = after;
    }
    cells
}

/// A backslash before a sign says that the sign is one of the words, as everywhere in Markdown.
fn unescaped(text: &str) -> String {
    let mut words = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        let sign = letters.next_if(|next| letter == '\\' && next.is_ascii_punctuation());
        words.push(sign.unwrap_or(letter));
    }
    words
}
