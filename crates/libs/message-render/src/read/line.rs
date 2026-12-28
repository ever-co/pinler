// SPDX-License-Identifier: Apache-2.0
//! Reads the words of one paragraph, with the marks in it, into the pieces of a line.

use ever_pinler_templates_api::{
    Condition, Field, FieldName, Line, LinkTo, Piece, QueryValue, Style, Words,
};
use markdown::mdast::Node;

use super::fault::{Fault, fault};
use super::part::{CLOSES, Held, Markdown, OPENS};
use super::token::Value;

/// How many signs stand inside each other at most. Bold, italic and a link are three.
const MAX_INSIDE: usize = 6;

/// A piece of a line before its conditions are put inside each other.
enum Item {
    Piece(Piece),
    If(Condition),
    Else,
    End,
}

/// Reads the lines of one stretch of text.
pub(super) struct Lines<'a> {
    text: &'a Markdown,
    held: &'a [Held],
    pub faults: Vec<Fault>,
}

impl<'a> Lines<'a> {
    pub(super) const fn new(text: &'a Markdown, held: &'a [Held]) -> Self {
        let faults = Vec::new();
        Self { text, held, faults }
    }

    pub(super) fn note(&mut self, line: usize, sentence: &str) {
        self.faults.push(fault(line, sentence));
    }

    /// The line of the text a node stands on.
    pub(super) fn number_of(&self, node: &Node) -> usize {
        let line = node.position().map_or(1, |place| place.start.line);
        let lines = &self.text.lines;
        let known = lines.get(line.saturating_sub(1)).or(lines.last());
        known.copied().unwrap_or(line)
    }

    /// Notes that there is no block for a node.
    pub(super) fn refuse(&mut self, node: &Node) {
        let sentence = match node {
            Node::Html(_) => "holds HTML. Take it out, or use a block.",
            Node::Code(_) | Node::InlineCode(_) => "holds code. Take it out.",
            Node::Image(_) | Node::ImageReference(_) => {
                "holds a picture. Take it out, and use a block for it."
            }
            Node::FootnoteDefinition(_) | Node::FootnoteReference(_) => {
                "holds a footnote. Take it out."
            }
            Node::Definition(_) | Node::LinkReference(_) => {
                "holds a link by its name. Write its address behind it."
            }
            _ => "holds something there is no block for. Take it out.",
        };
        self.note(self.number_of(node), sentence);
    }

    /// The pieces of a paragraph.
    pub(super) fn of(&mut self, nodes: &[Node], line: usize) -> Line {
        let mut items = Vec::new();
        self.items(nodes, &Style::default(), 0, &mut items);
        nested(items).unwrap_or_else(|| {
            let sentence = "must begin and end a condition in the same paragraph";
            self.note(line, sentence);
            Line::new()
        })
    }

    fn items(&mut self, nodes: &[Node], style: &Style, depth: usize, found: &mut Vec<Item>) {
        for node in nodes {
            let line = self.number_of(node);
            let mut inside = style.clone();
            let children = match node {
                Node::Text(text) => {
                    self.words(&text.value, style, found);
                    continue;
                }
                Node::Break(_) => {
                    found.push(Item::Piece(Piece::Break));
                    continue;
                }
                Node::Strong(strong) => {
                    inside.bold = true;
                    &strong.children
                }
                Node::Emphasis(emphasis) => {
                    inside.italic = true;
                    &emphasis.children
                }
                Node::Link(anchor) => {
                    inside.link = self.link_to(&anchor.url, anchor.title.as_ref(), line);
                    &anchor.children
                }
                _ => {
                    self.refuse(node);
                    continue;
                }
            };
            if depth >= MAX_INSIDE {
                self.note(line, "has too many signs inside each other");
            } else {
                self.items(children, &inside, depth + 1, found);
            }
        }
    }

    /// Words with marks in them. A new line in a paragraph is one for the reader too.
    fn words(&self, text: &str, style: &Style, found: &mut Vec<Item>) {
        let mut rest = text;
        while let Some(start) = rest.find([OPENS, '\n']) {
            let (words, sign) = rest.split_at(start);
            say(words, style, found);
            if let Some(after) = sign.strip_prefix('\n') {
                found.push(Item::Piece(Piece::Break));
                rest = after;
                continue;
            }
            let (held, after) = self.held_at(sign);
            match held {
                Some(Held::Value(Value::Said(words))) => say_all(words, style, found),
                Some(held) => found.push(item_of(held, style)),
                None => {}
            }
            rest = after;
        }
        say(rest, style, found);
    }

    /// What the mark at the beginning of a text stands for, and the text behind it.
    fn held_at<'t>(&self, sign: &'t str) -> (Option<&'a Held>, &'t str) {
        let inner = sign.strip_prefix(OPENS).unwrap_or(sign);
        let (number, after) = inner.split_once(CLOSES).unwrap_or((inner, ""));
        let index = number.parse::<usize>().ok();
        (index.and_then(|index| self.held.get(index)), after)
    }

    /// Where a link leads. A value stands in its query and nowhere else, unless the whole address comes with a filling.
    pub(super) fn link_to(
        &mut self,
        address: &str,
        title: Option<&String>,
        line: usize,
    ) -> Option<LinkTo> {
        if title.is_some() {
            self.note(line, "must have no title at its link");
        }
        if !address.contains(OPENS) {
            let address = address.to_owned();
            let values = Vec::new();
            return Some(LinkTo::Address { address, values });
        }
        let to = self.given(address).or_else(|| self.with_values(address));
        if to.is_none() {
            let sentence =
                "must have a value of its link in the query, as in ?plan={{ contact.plan }}";
            self.note(line, sentence);
        }
        to
    }

    /// A link that is one field and nothing else.
    fn given(&self, address: &str) -> Option<LinkTo> {
        self.field_alone(address).map(LinkTo::Given)
    }

    fn field_alone(&self, text: &str) -> Option<FieldName> {
        if !text.starts_with(OPENS) {
            return None;
        }
        match self.held_at(text) {
            (
                Some(Held::Value(Value::Field {
                    field,
                    when_empty: None,
                })),
                "",
            ) => Some(field.clone()),
            _ => None,
        }
    }

    fn with_values(&self, address: &str) -> Option<LinkTo> {
        let (address, fragment) = match address.split_once('#') {
            Some((address, fragment)) => (address, format!("#{fragment}")),
            None => (address, String::new()),
        };
        let (page, query) = address.split_once('?')?;
        let mut written = Vec::new();
        let mut values = Vec::new();
        for pair in query.split('&') {
            if !pair.contains(OPENS) {
                written.push(pair);
                continue;
            }
            let (name, value) = pair.split_once('=')?;
            let field = self.field_alone(value)?;
            let name = name.to_owned();
            values.push(QueryValue { name, field });
        }
        let query = if written.is_empty() {
            String::new()
        } else {
            format!("?{}", written.join("&"))
        };
        let address = format!("{page}{query}{fragment}");
        (!address.contains(OPENS)).then_some(LinkTo::Address { address, values })
    }
}

fn item_of(held: &Held, style: &Style) -> Item {
    match held {
        Held::If(condition) => Item::If(condition.clone()),
        Held::Else => Item::Else,
        Held::End => Item::End,
        Held::Value(value) => Item::Piece(piece_of(value, style)),
    }
}

pub(super) fn piece_of(value: &Value, style: &Style) -> Piece {
    let style = style.clone();
    match value {
        Value::Said(text) => Piece::Words(Words {
            text: text.clone(),
            style,
        }),
        Value::Field { field, when_empty } => Piece::Field(Field {
            field: field.clone(),
            when_empty: when_empty.clone(),
            style,
        }),
    }
}

/// Words as they were written between quotes, with their new lines.
fn say_all(words: &str, style: &Style, found: &mut Vec<Item>) {
    for (index, line) in words.split('\n').enumerate() {
        if index > 0 {
            found.push(Item::Piece(Piece::Break));
        }
        say(line, style, found);
    }
}

/// Adds words to the ones before them when they look the same.
fn say(text: &str, style: &Style, found: &mut Vec<Item>) {
    if text.is_empty() {
        return;
    }
    let text = text.replace('\t', " ");
    if let Some(Item::Piece(Piece::Words(before))) = found.last_mut()
        && before.style == *style
    {
        before.text.push_str(&text);
        return;
    }
    let style = style.clone();
    found.push(Item::Piece(Piece::Words(Words { text, style })));
}

/// A condition that did not end yet.
struct Open {
    condition: Condition,
    then: Line,
    otherwise: Option<Line>,
}

/// The pieces with their conditions inside each other, or nothing when one of them does not end here.
fn nested(items: Vec<Item>) -> Option<Line> {
    let mut line = Line::new();
    let mut open: Vec<Open> = Vec::new();
    for item in items {
        let piece = match item {
            Item::Piece(piece) => piece,
            Item::If(condition) => {
                open.push(Open {
                    condition,
                    then: Line::new(),
                    otherwise: None,
                });
                continue;
            }
            Item::Else => {
                open.last_mut()?.otherwise = Some(Line::new());
                continue;
            }
            Item::End => {
                let ended = open.pop()?;
                Piece::When {
                    condition: ended.condition,
                    then: ended.then,
                    otherwise: ended.otherwise.unwrap_or_default(),
                }
            }
        };
        match open.last_mut() {
            Some(inner) => inner
                .otherwise
                .as_mut()
                .unwrap_or(&mut inner.then)
                .push(piece),
            None => line.push(piece),
        }
    }
    open.is_empty().then_some(line)
}
