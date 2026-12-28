// SPDX-License-Identifier: Apache-2.0
//! Puts the values of one person into the blocks of a text.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use ever_pinler_templates_api::{
    Block, Condition, Content, Field, FieldName, FieldValue, Filling, GoesTo, HTML_BYTES, Line,
    LinkTo, MissingField, Piece, QueryValue, Style, TEXT_BYTES, TemplateText, WAY_OUT, WhenEmpty,
    WhyMissing,
};
use url::Url;

use crate::direction::{BEGINS, ENDS, runs_against};
use crate::filled::{Filled, FilledBlock, FilledLine, FilledPiece};
use crate::stranger::{is_of_others, web_addresses};
use crate::values::{Known, known, starts_a_line};

/// Why nobody gets this text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotFilled {
    /// These fields are missing, each named once with its reason.
    Missing(Vec<MissingField>),
    /// With these values it is longer than a message may be. Putting them in stopped there.
    /// [`message_too_long`](ever_pinler_templates_api::message_too_long) says it, with a code.
    TooLong,
}

/// The values no reader may see, with the reason.
pub(crate) type Refused = BTreeMap<FieldName, WhyMissing>;

/// A text with the values of one person.
#[derive(Debug)]
pub(crate) struct WithValues {
    pub(crate) text: Filled,
    /// The lines below it.
    pub(crate) below: Vec<FilledLine>,
    /// The text says something else for them, or does not show them.
    pub(crate) refused: Refused,
}

/// What this person reads, or every field that is missing, by its name. A field counts only where the text shows it to this
/// person, and one with other words for an empty value is never missing. What others wrote about a person counts as missing
/// when it looks like a message of their own, see [`stranger`](crate::stranger).
///
/// A value goes in as plain words. It never becomes a sign, and it changes nothing around it. For a condition, a "no" is
/// like a value nobody knows, and so is a value without one character a reader sees. A block that says nothing for this
/// person is left out.
///
/// `below` are the lines that stand below the text. What is missing in either is named together, and both share the room of a
/// message. Nobody outside this library gets what comes out: it has no footer around it and no mark, so a mail made of it
/// would go out unread. `from_the_right` says how the language of the text is written.
pub(crate) fn fill_with(
    text: &TemplateText,
    below: &[Line],
    filling: &Filling,
    from_the_right: bool,
) -> Result<WithValues, NotFilled> {
    let mut known = known(filling);
    loop {
        let making = Making {
            filling,
            known: &known,
            from_the_right,
            missing: BTreeMap::new(),
            touching: BTreeSet::new(),
            room: TEXT_BYTES,
            room_for_links: HTML_BYTES,
            is_too_long: false,
        };
        let (made, touching) = making.made(text, below);
        if touching.is_empty() || made == Err(NotFilled::TooLong) {
            let (text, below) = made?;
            let refused = known.into_iter().filter_map(|(field, known)| {
                let why = known.refused?;
                Some((field.clone(), why))
            });
            return Ok(WithValues {
                text,
                below,
                refused: refused.collect(),
            });
        }
        // Two values side by side can make a web address that neither of them holds, such as "evil." and "example". Each
        // turn takes out at least one field for good.
        for field in touching {
            if let Some(known) = known.get_mut(&field) {
                known.refused = Some(WhyMissing::LooksLikeAWebAddress);
            }
        }
    }
}

type Made = Result<(Filled, Vec<FilledLine>), NotFilled>;

/// The words of a line, for a place that has no second line and no style.
fn in_one_line(line: &FilledLine) -> String {
    let words = line.iter().map(|piece| match piece {
        FilledPiece::Words { text, is_apart, .. } => behind_a_wall(text, *is_apart),
        FilledPiece::Break => " ".into(),
    });
    let words: String = words.collect();
    words.replace(
        |letter: char| letter.is_control() || starts_a_line(letter),
        " ",
    )
}

/// Words of plain text, with a wall around a value that runs against it.
pub(crate) fn behind_a_wall(words: &str, is_apart: bool) -> Cow<'_, str> {
    if is_apart {
        [
            BEGINS.to_string().as_str(),
            words,
            ENDS.to_string().as_str(),
        ]
        .concat()
        .into()
    } else {
        words.into()
    }
}

fn says_something(line: &FilledLine) -> bool {
    line.iter()
        .any(|piece| matches!(piece, FilledPiece::Words { text, .. } if !text.trim().is_empty()))
}

/// The fields of others in a line that make a web address with what touches them.
fn touching(line: &FilledLine) -> BTreeSet<FieldName> {
    let mut whole = String::new();
    let mut of_others: Vec<(Range<usize>, &FieldName)> = Vec::new();
    for piece in line {
        let begins = whole.len();
        match piece {
            FilledPiece::Words { text, value, .. } => {
                whole.push_str(text);
                let field = value.as_ref().filter(|field| is_of_others(field));
                of_others.extend(field.map(|field| (begins..whole.len(), field)));
            }
            FilledPiece::Break => whole.push('\n'),
        }
    }
    if of_others.is_empty() {
        return BTreeSet::new();
    }
    let addresses = web_addresses(&whole);
    let is_in_one = |place: &Range<usize>| {
        let mut addresses = addresses.iter();
        addresses.any(|one| one.start < place.end && place.start < one.end)
    };
    let found = of_others.into_iter().filter(|(place, _)| is_in_one(place));
    found.map(|(_, field)| field.clone()).collect()
}

struct Making<'a> {
    filling: &'a Filling,
    known: &'a BTreeMap<&'a FieldName, Known>,
    from_the_right: bool,
    missing: BTreeMap<FieldName, WhyMissing>,
    touching: BTreeSet<FieldName>,
    /// How many bytes of words may still go in.
    room: usize,
    /// How many bytes of addresses may still go in.
    room_for_links: usize,
    is_too_long: bool,
}

impl<'a> Making<'a> {
    /// What this person reads with these values, and the fields that make a web address with what touches them.
    fn made(mut self, text: &'a TemplateText, below: &'a [Line]) -> (Made, BTreeSet<FieldName>) {
        let subject = self.line(&text.subject);
        let preview = self.line(&text.preview);
        let filled = Filled {
            subject: in_one_line(&subject),
            preview: in_one_line(&preview),
            blocks: self.blocks(&text.body.blocks),
        };
        let below = below.iter().filter_map(|line| self.said(line)).collect();
        let missing = self.missing.into_iter();
        let missing: Vec<_> = missing
            .map(|(field, why)| MissingField { field, why })
            .collect();
        let made = if self.is_too_long {
            Err(NotFilled::TooLong)
        } else if missing.is_empty() {
            Ok((filled, below))
        } else {
            Err(NotFilled::Missing(missing))
        };
        (made, self.touching)
    }

    fn blocks(&mut self, blocks: &'a [Block]) -> Vec<FilledBlock> {
        let mut shown = Vec::new();
        for block in blocks {
            if block.when.as_ref().is_none_or(|when| self.is_met(when)) {
                shown.extend(self.block(&block.content));
            }
        }
        shown
    }

    fn block(&mut self, content: &'a Content) -> Option<FilledBlock> {
        match content {
            Content::Heading { size, line } => {
                let size = *size;
                let line = self.said(line)?;
                Some(FilledBlock::Heading { size, line })
            }
            Content::Text { line } => self.said(line).map(FilledBlock::Text),
            Content::Quote { line } => self.said(line).map(FilledBlock::Quote),
            // The sentences for one person come later. Until then everybody reads the other text.
            Content::Personal(place) => self.said(&place.otherwise).map(FilledBlock::Text),
            Content::List { numbered, items } => {
                let numbered = *numbered;
                let items: Vec<FilledLine> =
                    items.iter().filter_map(|item| self.said(item)).collect();
                (!items.is_empty()).then_some(FilledBlock::List { numbered, items })
            }
            Content::Button { line, to } => {
                let line = self.said(line)?;
                let to = self.link(to)?;
                Some(FilledBlock::Button { line, to })
            }
            Content::Picture { picture, words, to } => Some(FilledBlock::Picture {
                picture: *picture,
                words: words.clone(),
                to: to.as_ref().and_then(|to| self.link(to)),
            }),
            Content::Line => Some(FilledBlock::Line),
            Content::Space { height } => Some(FilledBlock::Space(*height)),
            Content::Columns { columns } => {
                let columns: Vec<_> = columns.iter().map(|column| self.blocks(column)).collect();
                let has_words = columns.iter().any(|column| !column.is_empty());
                has_words.then_some(FilledBlock::Columns(columns))
            }
        }
    }

    /// A line, if it says something for this person.
    fn said(&mut self, line: &'a [Piece]) -> Option<FilledLine> {
        let line = self.line(line);
        says_something(&line).then_some(line)
    }

    fn line(&mut self, line: &'a [Piece]) -> FilledLine {
        let mut found = Vec::new();
        self.pieces(line, &mut found);
        self.touching.extend(touching(&found));
        found
    }

    fn pieces(&mut self, line: &'a [Piece], found: &mut FilledLine) {
        // A condition that shows nothing on a line of its own takes that line with it.
        let mut is_gap = false;
        for piece in line {
            let before = found.len();
            match piece {
                Piece::Words(words) => self.say(&words.text, None, &words.style, found),
                Piece::Field(field) => {
                    let (text, value) = self.value(field);
                    self.say(text, value, &field.style, found);
                }
                Piece::Break => {
                    let begins_a_line = matches!(found.last(), None | Some(FilledPiece::Break));
                    if !(is_gap && begins_a_line) {
                        found.push(FilledPiece::Break);
                    }
                }
                Piece::When {
                    condition,
                    then,
                    otherwise,
                } => {
                    let branch = if self.is_met(condition) {
                        then
                    } else {
                        otherwise
                    };
                    self.pieces(branch, found);
                }
            }
            is_gap = matches!(piece, Piece::When { .. }) && found.len() == before;
        }
    }

    /// `value` is the field that these words are the value of.
    fn say(
        &mut self,
        text: &str,
        value: Option<&FieldName>,
        style: &Style,
        found: &mut FilledLine,
    ) {
        let link = style.link.as_ref().and_then(|link| self.link(link));
        let Some(room) = self.room.checked_sub(text.len()) else {
            self.is_too_long = true;
            return;
        };
        self.room = room;
        if !text.is_empty() {
            found.push(FilledPiece::Words {
                text: text.to_owned(),
                value: value.cloned(),
                is_apart: value.is_some() && runs_against(text, self.from_the_right),
                bold: style.bold,
                italic: style.italic,
                link,
            });
        }
    }

    /// The words in the place of a field, with its name where they are its value. A missing one is noted.
    fn value(&mut self, field: &'a Field) -> (&'a str, Option<&'a FieldName>) {
        if let Some(words) = self.words_of(&field.field) {
            return (words, Some(&field.field));
        }
        if let Some(WhenEmpty::Say(words)) = &field.when_empty {
            return (words, None);
        }
        self.lacks(&field.field);
        ("", None)
    }

    fn lacks(&mut self, field: &FieldName) {
        let known = self.known.get(field);
        let why = known.and_then(|known| known.refused);
        self.missing
            .insert(field.clone(), why.unwrap_or(WhyMissing::Empty));
    }

    /// The words somebody knows for a field, as an address holds them. There they are letters of our own link.
    fn known_of(&self, field: &FieldName) -> Option<&'a str> {
        self.known.get(field).map(|known| known.words.as_str())
    }

    /// The same for a place where a reader sees them.
    fn words_of(&self, field: &FieldName) -> Option<&'a str> {
        let known = self.known.get(field);
        let known = known.filter(|known| known.refused.is_none())?;
        Some(&known.words)
    }

    fn is_met(&self, condition: &Condition) -> bool {
        let is_yes = |field| self.filling.values.get(field) == Some(&FieldValue::YesNo(true));
        let is_known = |field| is_yes(field) || self.words_of(field).is_some();
        match condition {
            Condition::Known(field) => is_known(field),
            Condition::NotKnown(field) => !is_known(field),
            Condition::IsYes(field) => is_yes(field),
        }
    }

    /// Where a link leads for this person. A missing value or address is noted.
    fn link(&mut self, to: &LinkTo) -> Option<GoesTo> {
        match to {
            LinkTo::Given(name) if name.as_str() == WAY_OUT => Some(GoesTo::WayOut),
            LinkTo::Given(name) => {
                let Some(link) = self.filling.links.get(name) else {
                    self.lacks(name);
                    return None;
                };
                let address = self.address(&link.address, &[])?;
                Some(if link.lets_in {
                    GoesTo::LetsIn { address }
                } else {
                    GoesTo::Page {
                        address,
                        holds_a_value: false,
                    }
                })
            }
            LinkTo::Address { address, values } => Some(GoesTo::Page {
                address: self.address(address, values)?,
                holds_a_value: !values.is_empty(),
            }),
        }
    }

    /// An address with its values, as long as there is room for it.
    fn address(&mut self, address: &str, values: &[QueryValue]) -> Option<String> {
        let whole = self.with_values(address, values);
        let Some(room) = self.room_for_links.checked_sub(whole.len()) else {
            self.is_too_long = true;
            return None;
        };
        self.room_for_links = room;
        Some(whole)
    }

    fn with_values(&mut self, address: &str, values: &[QueryValue]) -> String {
        if self.is_too_long {
            return address.to_owned();
        }
        let mut pairs = Vec::new();
        for value in values {
            match self.known_of(&value.field) {
                Some(words) => pairs.push((&value.name, words)),
                None => {
                    self.lacks(&value.field);
                }
            }
        }
        let url = Url::parse(address).ok().filter(|_| !pairs.is_empty());
        let Some(mut url) = url else {
            return address.to_owned();
        };
        url.query_pairs_mut().extend_pairs(pairs);
        url.into()
    }
}
