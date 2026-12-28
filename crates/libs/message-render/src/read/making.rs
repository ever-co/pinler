// SPDX-License-Identifier: Apache-2.0
//! Makes blocks of the stretches of a text: it puts conditions around them, and blocks into columns.

use ever_pinler_templates_api::{Block, Condition, Content, Line, PersonalPlace, Piece};

use super::fault::{Fault, fault};
use super::fence::{Fence, Stretch, fence_of, stretches_of};
use super::markdown;
use super::part::{Held, Markdown, Part};

/// A condition around a block, and whether it has to be met or not.
#[derive(Debug, Clone)]
struct Around {
    condition: Condition,
    is_met: bool,
}

impl Around {
    /// The one condition that says the same, if there is one. There is none for "is not yes".
    fn alone(&self) -> Option<Condition> {
        match (&self.condition, self.is_met) {
            (condition, true) => Some(condition.clone()),
            (Condition::Known(field), false) => Some(Condition::NotKnown(field.clone())),
            (Condition::NotKnown(field), false) => Some(Condition::Known(field.clone())),
            (Condition::IsYes(_), false) => None,
        }
    }

    /// A line that shows only then.
    fn inside(self, line: Line) -> Line {
        let (then, otherwise) = if self.is_met {
            (line, Line::new())
        } else {
            (Line::new(), line)
        };
        let condition = self.condition;
        vec![Piece::When {
            condition,
            then,
            otherwise,
        }]
    }
}

/// Something between `:::` lines that did not end yet.
#[derive(Debug)]
struct Open {
    what: Inside,
    line: usize,
    /// How many conditions stand around it.
    depth: usize,
    /// The blocks before it, and where they stand.
    before: Vec<Block>,
    path: String,
}

#[derive(Debug)]
enum Inside {
    /// The columns that ended.
    Columns(Vec<Vec<Block>>),
    Personal(PersonalPlace),
}

impl Inside {
    const fn sign(&self) -> &'static str {
        match self {
            Self::Columns(_) => "::: columns",
            Self::Personal(_) => "::: personal",
        }
    }
}

/// The blocks of a text while they are made.
#[derive(Debug)]
pub(super) struct Making {
    held: Vec<Held>,
    /// The lines and signs of all the stretches read so far.
    in_all: usize,
    open: Vec<Open>,
    /// The blocks where the text is now, and the name of that place, such as `blocks.3.columns.1`.
    blocks: Vec<Block>,
    path: String,
    places: Places,
    faults: Vec<Fault>,
}

/// The line each block was written on, by its place.
pub(super) type Places = Vec<(String, usize)>;

impl Making {
    pub(super) fn new(held: Vec<Held>) -> Self {
        Self {
            held,
            in_all: 0,
            open: Vec::new(),
            blocks: Vec::new(),
            path: "blocks".to_owned(),
            places: Places::new(),
            faults: Vec::new(),
        }
    }

    /// The blocks of these stretches with the line of each, or everything that is wrong.
    pub(super) fn all(mut self, parts: Vec<Part>) -> Result<(Vec<Block>, Places), Vec<Fault>> {
        self.add(parts, &[]);
        if self.faults.is_empty() {
            Ok((self.blocks, self.places))
        } else {
            Err(self.faults)
        }
    }

    fn add(&mut self, parts: Vec<Part>, around: &[Around]) {
        let open = self.open.len();
        for part in parts {
            match part {
                Part::Markdown(text) => {
                    for stretch in stretches_of(&text) {
                        self.stretch(&stretch, around);
                    }
                }
                Part::When {
                    condition,
                    then,
                    otherwise,
                } => {
                    for (parts, is_met) in [(then, true), (otherwise, false)] {
                        let condition = condition.clone();
                        let one = Around { condition, is_met };
                        self.add(parts, &[around, &[one]].concat());
                    }
                }
            }
        }
        // What begins under a condition ends under it.
        while self.open.len() > open {
            if let Some((open, _)) = self.close() {
                let sentence = format!(
                    "opens {} and does not end it with ::: end",
                    open.what.sign()
                );
                self.faults.push(fault(open.line, sentence));
            }
        }
    }

    fn stretch(&mut self, stretch: &Stretch, around: &[Around]) {
        let text = match stretch {
            Stretch::Markdown(text) => {
                let (held, in_all) = (&self.held, &mut self.in_all);
                let contents = markdown::contents_of(text, held, in_all, &mut self.faults);
                for (content, line) in contents {
                    self.block(content, line, around);
                }
                return;
            }
            Stretch::Fence(text) => text,
        };
        match fence_of(text, &self.held, &mut self.in_all) {
            Ok(fence) => self.fence(fence, text, around),
            Err(wrong) => self.faults.extend(wrong),
        }
    }

    fn fence(&mut self, fence: Fence, text: &Markdown, around: &[Around]) {
        let line = text.lines.first().copied().unwrap_or(1);
        match fence {
            Fence::Block(content) => self.block(content, line, around),
            Fence::Columns => self.begin(Inside::Columns(Vec::new()), line, around),
            Fence::Personal(place) => self.begin(Inside::Personal(place), line, around),
            Fence::Next => self.next(line, around),
            Fence::End => self.end(line, around),
        }
    }

    fn begin(&mut self, what: Inside, line: usize, around: &[Around]) {
        let number = self.blocks.len() + 1;
        let inside = match what {
            Inside::Columns(_) => format!("{}.{number}.columns.1", self.path),
            Inside::Personal(_) => format!("{}.{number}", self.path),
        };
        self.open.push(Open {
            what,
            line,
            depth: around.len(),
            before: std::mem::take(&mut self.blocks),
            path: std::mem::replace(&mut self.path, inside),
        });
    }

    fn next(&mut self, line: usize, around: &[Around]) {
        let sentence = "has ::: next without a ::: columns before it that it belongs to";
        let Some(open) = self
            .open
            .last_mut()
            .filter(|open| open.depth == around.len())
        else {
            return self.faults.push(fault(line, sentence));
        };
        let Inside::Columns(columns) = &mut open.what else {
            return self.faults.push(fault(line, sentence));
        };
        columns.push(std::mem::take(&mut self.blocks));
        if let Some((columns_at, _)) = self.path.rsplit_once('.') {
            self.path = format!("{columns_at}.{}", columns.len() + 1);
        }
    }

    fn end(&mut self, line: usize, around: &[Around]) {
        let is_here = |open: &Open| open.depth == around.len();
        let closed = self.open.last().is_some_and(is_here).then(|| self.close());
        let Some((open, blocks)) = closed.flatten() else {
            let sentence =
                "has ::: end without a ::: columns or ::: personal before it that it belongs to";
            return self.faults.push(fault(line, sentence));
        };
        let content = match open.what {
            Inside::Columns(mut columns) => {
                columns.push(blocks);
                Content::Columns { columns }
            }
            Inside::Personal(mut place) => {
                match blocks.as_slice() {
                    [] => {}
                    [
                        Block {
                            when: None,
                            content: Content::Text { line },
                        },
                    ] => place.otherwise.clone_from(line),
                    _ => {
                        let sentence = "must have one paragraph between ::: personal and ::: end";
                        self.faults.push(fault(open.line, sentence));
                    }
                }
                Content::Personal(place)
            }
        };
        self.block(content, open.line, around);
    }

    /// Goes back to the blocks around what is open, and answers those that stood last inside it.
    fn close(&mut self) -> Option<(Open, Vec<Block>)> {
        let mut open = self.open.pop()?;
        let inside = std::mem::replace(&mut self.blocks, std::mem::take(&mut open.before));
        self.path = std::mem::take(&mut open.path);
        Some((open, inside))
    }

    /// A block has one condition. The others go around its words, where they may stand inside each other.
    fn block(&mut self, mut content: Content, line: usize, around: &[Around]) {
        // Those around the columns it stands in are theirs.
        let around = &around[self.open.last().map_or(0, |open| open.depth)..];
        let when = around.first().and_then(Around::alone);
        let inner = &around[usize::from(when.is_some())..];
        for one in inner.iter().rev() {
            if let Err(what) = put_around(&mut content, one) {
                let sentence = format!("must have at most one condition around {what}");
                self.faults.push(fault(line, sentence));
                break;
            }
        }
        self.blocks.push(Block { when, content });
        let place = format!("{}.{}", self.path, self.blocks.len());
        self.places.push((place, line));
    }
}

/// Puts a condition around the words of a block, or says what it is when it has none.
fn put_around(content: &mut Content, one: &Around) -> Result<(), &'static str> {
    let lines = match content {
        Content::Heading { line, .. }
        | Content::Text { line }
        | Content::Quote { line }
        | Content::Button { line, .. } => std::slice::from_mut(line),
        Content::List { items, .. } => items.as_mut_slice(),
        Content::Picture { .. } => return Err("a picture"),
        Content::Line => return Err("a line across"),
        Content::Space { .. } => return Err("an empty space"),
        Content::Columns { .. } => return Err("columns"),
        Content::Personal(_) => return Err("a place for one person"),
    };
    for line in lines {
        let words = std::mem::take(line);
        *line = one.clone().inside(words);
    }
    Ok(())
}
