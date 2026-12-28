// SPDX-License-Identifier: Apache-2.0
//! Writes the pieces of a line as Markdown.

use ever_pinler_templates_api::{
    Condition, Field, Line, LinkTo, Piece, QueryValue, Style, WhenEmpty,
};

/// Words between quotes, but none: they keep what stands before them from what stands behind.
const NOTHING: &str = "{{ \"\" }}";

/// How words are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Care {
    /// As a person would write them.
    Usual,
    /// All of them between quotes, so that none is a sign.
    Quoted,
}

/// A paragraph. A new line in it is one in the text too.
pub(super) fn paragraph(line: &Line, care: Care) -> String {
    let mut making = Writing {
        written: String::new(),
        care,
        has_lines: true,
        at: At::Line,
    };
    making.pieces(line, 0);
    making.end();
    if making.written.is_empty() {
        making.written.push_str(NOTHING);
    }
    making.written
}

/// A paragraph that stands alone. When it is one link, it says that it is no button.
pub(super) fn paragraph_alone(line: &Line, care: Care) -> String {
    let mut written = paragraph(line, care);
    let page = line.first().and_then(link_of);
    if page.is_some() && line.iter().all(|piece| link_of(piece) == page) {
        written.push_str(NOTHING);
    }
    written
}

/// A line that has to stay one: a heading, what stands on a button.
pub(super) fn in_one_line(line: &Line, care: Care) -> String {
    let mut making = Writing {
        written: String::new(),
        care,
        has_lines: false,
        at: At::Line,
    };
    making.pieces(line, 0);
    making.written
}

/// A subject or a preview. Nothing in it is a sign of Markdown.
pub(super) fn plain(line: &Line) -> String {
    let mut written = String::new();
    for piece in line {
        match piece {
            Piece::Words(words) => plain_words(&words.text, &mut written),
            Piece::Field(field) => written.push_str(&field_of(field)),
            Piece::Break => written.push_str(&said("\n")),
            Piece::When {
                condition,
                then,
                otherwise,
            } => {
                written.push_str(&step("if", Some(condition)));
                written.push_str(&plain(then));
                if !otherwise.is_empty() {
                    written.push_str(&step("else", None));
                    written.push_str(&plain(otherwise));
                }
                written.push_str(&step("endif", None));
            }
        }
    }
    written
}

fn plain_words(text: &str, written: &mut String) {
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let sign = ["{{", "{%", "{#"]
            .into_iter()
            .find(|sign| rest.starts_with(sign));
        let sign = sign.or((rest == "{").then_some("{"));
        if let Some(sign) = sign {
            written.push_str(&said(sign));
            rest = &rest[sign.len()..];
        } else {
            written.push(letter);
            rest = &rest[letter.len_utf8()..];
        }
    }
}

/// Words in a line with `:::`, where a `|` ends them.
pub(super) fn cell(text: &str) -> String {
    let (before, words, after) = without_space_around(text);
    let mut written = said_unless_empty(before);
    let mut last = None;
    for letter in words.chars() {
        let is_sign = matches!(letter, '\\' | '|') || begins_a_place(last, letter);
        written.extend(is_sign.then_some('\\'));
        written.push(letter);
        last = Some(letter);
    }
    written.push_str(&said_unless_empty(after));
    written
}

/// Where a link leads. `ends` are the signs that would end the address where it stands.
pub(super) fn address(to: &LinkTo, ends: &[char]) -> String {
    let (address, values) = match to {
        LinkTo::Given(name) => return format!("{{{{ {name} }}}}"),
        LinkTo::Address { address, values } => (address, values),
    };
    let (page, fragment) = match address.split_once('#') {
        Some((page, fragment)) if !values.is_empty() => (page, format!("#{fragment}")),
        _ => (address.as_str(), String::new()),
    };
    let mut written = escaped_address(page, ends);
    let mut sign = if page.contains('?') { '&' } else { '?' };
    for QueryValue { name, field } in values {
        let value = format!("{sign}{name}={{{{ {field} }}}}");
        written.push_str(&value);
        sign = '&';
    }
    written.push_str(&escaped_address(&fragment, ends));
    written
}

fn escaped_address(address: &str, ends: &[char]) -> String {
    let mut written = String::with_capacity(address.len());
    let mut last = None;
    for (index, letter) in address.char_indices() {
        let is_sign = ends.contains(&letter)
            || begins_a_place(last, letter)
            || letter == '\\'
            || (letter == '&' && ends.contains(&')') && is_character(&address[index..]));
        written.extend(is_sign.then_some('\\'));
        written.push(letter);
        last = Some(letter);
    }
    written
}

/// The sign where something begins or ends that shows only sometimes.
pub(super) fn step(word: &str, condition: Option<&Condition>) -> String {
    match condition {
        None => format!("{{% {word} %}}"),
        Some(Condition::Known(field)) => format!("{{% {word} {field} %}}"),
        Some(Condition::NotKnown(field)) => format!("{{% {word} not {field} %}}"),
        Some(Condition::IsYes(field)) => format!("{{% {word} {field} is yes %}}"),
    }
}

fn field_of(field: &Field) -> String {
    let name = &field.field;
    match &field.when_empty {
        None => format!("{{{{ {name} }}}}"),
        Some(WhenEmpty::Say(words)) => format!("{{{{ {name} | default({}) }}}}", quoted(words)),
        Some(WhenEmpty::LeaveOut) => format!("{{{{ {name} | leave_out }}}}"),
    }
}

/// Words that are no sign, whatever they hold.
fn said(words: &str) -> String {
    format!("{{{{ {} }}}}", quoted(words))
}

fn said_unless_empty(words: &str) -> String {
    if words.is_empty() {
        String::new()
    } else {
        said(words)
    }
}

fn quoted(words: &str) -> String {
    let words = words.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", words.replace('\n', "\\n"))
}

/// The space before the words, the words, and the space behind them. Space alone stands before.
fn without_space_around(text: &str) -> (&str, &str, &str) {
    let (before, rest) = text.split_at(text.len() - text.trim_start().len());
    let (words, after) = rest.split_at(rest.trim_end().len());
    (before, words, after)
}

/// Whether two letters beside each other would begin a field, a condition or a note.
const fn begins_a_place(before: Option<char>, letter: char) -> bool {
    matches!((before, letter), (Some('{'), '{' | '%' | '#'))
}

/// Whether this is a letter written as `&amp;`.
fn is_character(text: &str) -> bool {
    let name = text.strip_prefix('&').and_then(|rest| rest.split_once(';'));
    name.is_some_and(|(name, _)| {
        let name = name.strip_prefix('#').unwrap_or(name);
        !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

fn style_of(piece: &Piece) -> Option<&Style> {
    match piece {
        Piece::Words(words) => Some(&words.style),
        Piece::Field(field) => Some(&field.style),
        Piece::Break | Piece::When { .. } => None,
    }
}

fn link_of(piece: &Piece) -> Option<&LinkTo> {
    style_of(piece)?.link.as_ref()
}

/// Where the writing stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    /// At the beginning of a line, where space is lost and some letters make a list or a heading of it.
    Line,
    /// Behind the sign of a condition. What follows may be read as the beginning of a line.
    Condition,
    /// Behind words.
    Words,
}

/// What follows some words of one look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// The end of the line, where space is lost.
    End,
    /// A field, a condition or its end. Markdown takes it for a letter.
    Place,
    /// The sign of a link.
    Sign,
}

struct Writing {
    written: String,
    care: Care,
    /// Whether a new line may stand in it as one.
    has_lines: bool,
    at: At,
}

impl Writing {
    /// Writes pieces that stand inside so many conditions.
    fn pieces(&mut self, pieces: &[Piece], depth: usize) {
        let mut rest = pieces;
        while let Some(first) = rest.first() {
            match first {
                Piece::Break => {
                    self.new_line();
                    rest = &rest[1..];
                }
                Piece::When {
                    condition,
                    then,
                    otherwise,
                } => {
                    self.when(condition, then, otherwise, depth);
                    rest = &rest[1..];
                }
                Piece::Words(_) | Piece::Field(_) => {
                    let link = link_of(first);
                    let is_alike =
                        |piece: &Piece| style_of(piece).is_some() && link_of(piece) == link;
                    let end = rest.iter().position(|piece| !is_alike(piece));
                    let (alike, after) = rest.split_at(end.unwrap_or(rest.len()));
                    let next = match after.first() {
                        Some(Piece::Break) if self.has_lines => Next::End,
                        None if depth == 0 => Next::End,
                        Some(Piece::Words(_) | Piece::Field(_)) => Next::Sign,
                        _ => Next::Place,
                    };
                    self.linked(alike, link, next);
                    rest = after;
                }
            }
        }
    }

    fn new_line(&mut self) {
        if !self.has_lines || self.care == Care::Quoted {
            self.put(&said("\n"));
            return;
        }
        if self.at != At::Words {
            self.written.push_str(NOTHING);
        }
        self.written.push('\n');
        self.at = At::Line;
    }

    /// Ends a paragraph or what shows under a condition. A new line at its end would be lost.
    fn end(&mut self) {
        if self.written.ends_with('\n') {
            self.put(NOTHING);
        }
    }

    fn put(&mut self, sign: &str) {
        self.written.push_str(sign);
        self.at = At::Words;
    }

    fn when(&mut self, condition: &Condition, then: &Line, otherwise: &Line, depth: usize) {
        let (mut word, mut condition, mut then, mut otherwise) = ("if", condition, then, otherwise);
        loop {
            self.put(&step(word, Some(condition)));
            self.at = At::Condition;
            self.pieces(then, depth + 1);
            self.end();
            let [
                Piece::When {
                    condition: next,
                    then: more,
                    otherwise: rest,
                },
            ] = otherwise.as_slice()
            else {
                break;
            };
            (word, condition, then, otherwise) = ("elif", next, more, rest);
        }
        if !otherwise.is_empty() {
            self.put(&step("else", None));
            self.at = At::Condition;
            self.pieces(otherwise, depth + 1);
            self.end();
        }
        self.put(&step("endif", None));
    }

    /// Pieces that lead to one page, or to none.
    fn linked(&mut self, pieces: &[Piece], link: Option<&LinkTo>, next: Next) {
        let Some(link) = link else {
            return self.styled(pieces, next);
        };
        // `![` would begin a picture.
        if self.written.ends_with('!') {
            self.written.pop();
            self.written.push_str("\\!");
        }
        self.put("[");
        self.styled(pieces, Next::Sign);
        self.put(&format!("]({})", address(link, &['(', ')'])));
    }

    fn styled(&mut self, pieces: &[Piece], next: Next) {
        let look = |piece: &Piece| style_of(piece).map(|style| (style.bold, style.italic));
        let mut rest = pieces;
        while let Some(first) = rest.first() {
            let end = rest.iter().position(|piece| look(piece) != look(first));
            let (alike, after) = rest.split_at(end.unwrap_or(rest.len()));
            rest = after;
            let sign = match look(first) {
                Some((true, true)) => "***",
                Some((true, false)) => "**",
                Some((false, true)) => "*",
                _ => "",
            };
            if sign.is_empty() {
                self.leaves(alike, false, next == Next::End && rest.is_empty());
                continue;
            }
            // Two stars beside each other are one sign.
            if self.care == Care::Quoted || self.written.ends_with('*') {
                self.put(NOTHING);
            }
            // Between a word and another sign, stars are no sign at all.
            let is_after_a_word = self.written.ends_with(is_a_letter_or_ends_a_place);
            self.put(sign);
            let begins_with_a_sign = |letter: char| !letter.is_alphanumeric() && letter != ' ';
            if is_after_a_word && first_letter(alike).is_some_and(begins_with_a_sign) {
                self.put(NOTHING);
            }
            self.leaves(alike, true, true);
            let is_before_a_word = first_letter(rest).map_or(
                next == Next::Place && rest.is_empty(),
                char::is_alphanumeric,
            );
            if is_before_a_word && !self.written.ends_with(is_a_letter_or_ends_a_place) {
                self.put(NOTHING);
            }
            self.put(sign);
            if self.care == Care::Quoted {
                self.put(NOTHING);
            }
        }
    }

    /// Words and fields of one look. Space at an edge that would lose it stands between quotes.
    fn leaves(&mut self, pieces: &[Piece], begins_a_look: bool, ends_something: bool) {
        for (index, piece) in pieces.iter().enumerate() {
            match piece {
                Piece::Words(words) => {
                    let keeps_before = (begins_a_look && index == 0) || self.at == At::Line;
                    let keeps_after = ends_something && index + 1 == pieces.len();
                    self.words(&words.text, keeps_before, keeps_after);
                }
                Piece::Field(field) => self.put(&field_of(field)),
                Piece::Break | Piece::When { .. } => {}
            }
        }
    }

    fn words(&mut self, text: &str, keeps_before: bool, keeps_after: bool) {
        if self.care == Care::Quoted {
            return self.put(&said(text));
        }
        let (before, words, after) = without_space_around(text);
        if !before.is_empty() && keeps_before {
            self.put(&said(before));
        } else {
            self.written.push_str(before);
        }
        let may_begin_a_block = self.has_lines && self.at != At::Words;
        let sign = may_begin_a_block.then(|| sign_at_the_beginning(words));
        self.escaped(words, sign.flatten());
        if !after.is_empty() && keeps_after {
            self.put(&said(after));
        } else {
            self.written.push_str(after);
        }
        self.at = At::Words;
    }

    /// Writes words with a backslash before each letter that would be a sign, and before the one at this place.
    fn escaped(&mut self, words: &str, sign: Option<usize>) {
        let mut last: Option<char> = None;
        for (index, letter) in words.char_indices() {
            let rest = &words[index..];
            let next = rest[letter.len_utf8()..].chars().next();
            let is_in_a_word =
                last.is_some_and(char::is_alphanumeric) && next.is_some_and(char::is_alphanumeric);
            let is_sign = match letter {
                '\\' | '`' | '*' | '[' | ']' => true,
                '_' => !is_in_a_word,
                '^' => last.is_none(),
                '<' => next.is_none_or(|next| next.is_ascii_alphabetic() || "/!?".contains(next)),
                '&' => is_character(rest),
                _ => begins_a_place(last, letter),
            };
            if letter == '{' && next.is_none() {
                self.written.push_str(&said("{"));
                return;
            }
            self.written
                .extend((is_sign || sign == Some(index)).then_some('\\'));
            self.written.push(letter);
            last = Some(letter);
        }
    }
}

fn is_a_letter_or_ends_a_place(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '}'
}

/// The first letter of what is written next. A field counts as one.
fn first_letter(pieces: &[Piece]) -> Option<char> {
    match pieces.first()? {
        Piece::Words(words) => words.text.chars().next(),
        Piece::Field(_) => Some('x'),
        Piece::Break | Piece::When { .. } => None,
    }
}

/// The place of the letter that makes something else than a paragraph of a line that begins with these words: a list, a
/// heading, a quote, a line across, a table.
fn sign_at_the_beginning(words: &str) -> Option<usize> {
    let ends_there = |rest: &str| rest.is_empty() || rest.starts_with(char::is_whitespace);
    let is_ruled = |words: &str| words.chars().all(|letter| "-:| ".contains(letter));
    let is_sign = match words.chars().next()? {
        '-' => ends_there(&words[1..]) || is_ruled(words),
        '+' => ends_there(&words[1..]),
        '#' => ends_there(words.trim_start_matches('#')),
        ':' => words.starts_with(":::") || is_ruled(words),
        '~' => words.starts_with("~~~"),
        '>' | '|' => true,
        first if first.is_ascii_digit() => {
            let rest = words.trim_start_matches(|letter: char| letter.is_ascii_digit());
            let is_counted = rest.starts_with(['.', ')']) && ends_there(&rest[1..]);
            return is_counted.then_some(words.len() - rest.len());
        }
        _ => false,
    };
    is_sign.then_some(0)
}
