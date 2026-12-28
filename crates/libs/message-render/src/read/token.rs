// SPDX-License-Identifier: Apache-2.0
//! Takes a written text apart: words, values, and the signs around what shows only sometimes.

use ever_pinler_templates_api::{Condition, FieldName, WhenEmpty};

use super::Parts;
use super::fault::{Fault, fault};
use super::part::{CLOSES, OPENS};

/// How many fields, conditions and parts a text has at most, those of its parts too. Nobody writes so many, and each is a
/// place for a value.
const MAX_PLACES: usize = 1_000;

/// How many texts are taken in inside each other at most.
const MAX_TAKEN_IN: usize = 5;

/// Where a stretch of the text stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    /// The line of its first character, from 1.
    pub line: usize,
    /// Whether what follows a new line stands one line further. In a text that was taken in it does not: a person finds all of
    /// it at the line that takes it in.
    pub moves: bool,
}

impl Place {
    fn after(self, text: &str) -> Self {
        let lines = if self.moves {
            text.matches('\n').count()
        } else {
            0
        };
        Self {
            line: self.line + lines,
            ..self
        }
    }
}

/// A place for something that is no sign, whatever it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Value {
    Field {
        field: FieldName,
        when_empty: Option<WhenEmpty>,
    },
    /// Words between quotes, for those that would be a sign otherwise. `\n` among them is a new line, and none at all keep
    /// what stands before them from what stands behind.
    Said(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Token {
    Words(String),
    Value(Value),
    If(Condition),
    Elif(Condition),
    Else,
    End,
}

/// Takes texts apart, those they take in too.
pub(super) struct Tokens<'a> {
    parts: &'a Parts,
    /// The texts that are being taken in right now, each inside the one before.
    inside: Vec<&'a str>,
    /// How many bytes may still be taken in.
    left: usize,
    /// How many fields, conditions and parts there were.
    places: usize,
    pub found: Vec<(Token, Place)>,
}

impl<'a> Tokens<'a> {
    pub(super) const fn new(parts: &'a Parts, most: usize) -> Self {
        Self {
            parts,
            inside: Vec::new(),
            left: most,
            places: 0,
            found: Vec::new(),
        }
    }

    /// Reads a text that begins at this place.
    pub(super) fn read(&mut self, text: &str, mut at: Place) -> Result<(), Fault> {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if let Some(wrong) = text.find(cannot_be_shown) {
            let at = at.after(&text[..wrong]);
            return Err(fault(at.line, "holds a character that cannot be shown"));
        }
        let mut rest = text.as_str();
        while let Some(start) = next_sign(rest) {
            let (words, sign) = rest.split_at(start);
            self.words(words, at);
            at = at.after(words);
            let (inner, after) = inside_of(sign, at.line)?;
            let is_value = sign.starts_with("{{");
            if is_value || !matches!(inner, "else" | "endif") {
                self.places += 1;
            }
            if self.places > MAX_PLACES {
                let sentence = format!("must have at most {MAX_PLACES} fields and conditions");
                return Err(fault(at.line, sentence));
            }
            if is_value {
                let value = value_of(inner, at.line)?;
                self.found.push((Token::Value(value), at));
            } else {
                self.step(inner, at)?;
            }
            rest = after;
        }
        self.words(rest, at);
        Ok(())
    }

    fn words(&mut self, words: &str, at: Place) {
        if !words.is_empty() {
            self.found.push((Token::Words(words.to_owned()), at));
        }
    }

    /// What stands between `{%` and `%}`.
    fn step(&mut self, inner: &str, at: Place) -> Result<(), Fault> {
        let (word, rest) = inner.split_once(char::is_whitespace).unwrap_or((inner, ""));
        let rest = rest.trim();
        let token = match (word, rest) {
            ("if", _) => Token::If(condition_of(rest, at.line)?),
            ("elif", _) => Token::Elif(condition_of(rest, at.line)?),
            ("else", "") => Token::Else,
            ("endif", "") => Token::End,
            ("include", _) => return self.take_in(rest, at),
            _ => {
                let sentence = format!(
                    "holds {{% {inner} %}}. Only if, elif, else, endif and include are known here."
                );
                return Err(fault(at.line, sentence));
            }
        };
        self.found.push((token, at));
        Ok(())
    }

    fn take_in(&mut self, rest: &str, at: Place) -> Result<(), Fault> {
        let name = whole_quote(rest).ok_or_else(|| {
            fault(
                at.line,
                "must name the part between quotes, as in {% include \"name\" %}",
            )
        })?;
        let Some((name, text)) = self.parts.get_key_value(&name) else {
            let sentence = format!("names a part that does not exist: {name}");
            return Err(fault(at.line, sentence));
        };
        if self.inside.contains(&name.as_str()) {
            let sentence = format!("takes in a part that takes in itself: {name}");
            return Err(fault(at.line, sentence));
        }
        if self.inside.len() == MAX_TAKEN_IN {
            let sentence = format!("must have at most {MAX_TAKEN_IN} parts inside each other");
            return Err(fault(at.line, sentence));
        }
        self.left = self
            .left
            .checked_sub(text.len())
            .ok_or_else(|| fault(at.line, "makes the text too long with its parts"))?;
        let before = self.found.len();
        self.inside.push(name);
        self.read(text, Place { moves: false, ..at })?;
        self.inside.pop();
        if !is_whole(&self.found[before..]) {
            let sentence =
                format!("takes in a part that begins a condition or ends one of another: {name}");
            return Err(fault(at.line, sentence));
        }
        Ok(())
    }
}

/// The two characters of a mark, and everything that is neither a letter nor a new line.
fn cannot_be_shown(letter: char) -> bool {
    let is_a_mark = letter == OPENS || letter == CLOSES;
    is_a_mark || (letter.is_control() && letter != '\n' && letter != '\t')
}

/// Whether every condition that begins here ends here too, and no other one does.
fn is_whole(tokens: &[(Token, Place)]) -> bool {
    let mut open = 0_usize;
    for (token, _) in tokens {
        match token {
            Token::If(_) => open += 1,
            Token::Elif(_) | Token::Else | Token::End if open == 0 => return false,
            Token::End => open -= 1,
            _ => {}
        }
    }
    open == 0
}

fn next_sign(text: &str) -> Option<usize> {
    let mut opens = text.match_indices('{').map(|(at, _)| at);
    opens.find(|at| matches!(text.as_bytes().get(at + 1), Some(b'{' | b'%' | b'#')))
}

/// What stands between a sign and its end, and the text after it. An end inside quotes is none.
fn inside_of(sign: &str, line: usize) -> Result<(&str, &str), Fault> {
    let (begin, body) = sign.split_at(2);
    let end = match begin {
        "{{" => "}}",
        "{%" => "%}",
        _ => return Err(fault(line, "holds a note between {# and #}. Take it out.")),
    };
    let mut quote = None;
    let mut is_escaped = false;
    for (index, letter) in body.char_indices() {
        if letter == '\n' {
            break;
        }
        match quote {
            Some(_) if is_escaped => is_escaped = false,
            Some(_) if letter == '\\' => is_escaped = true,
            Some(open) if letter == open => quote = None,
            None if letter == '"' || letter == '\'' => quote = Some(letter),
            None if body[index..].starts_with(end) => {
                return Ok((body[..index].trim(), &body[index + end.len()..]));
            }
            Some(_) | None => {}
        }
    }
    let sentence = format!("opens {begin} and does not close it with {end} on the same line");
    Err(fault(line, sentence))
}

/// Words between two quotes, and what follows them.
fn quote(text: &str) -> Option<(String, &str)> {
    let mut letters = text.char_indices();
    let (_, open) = letters.next()?;
    if open != '"' && open != '\'' {
        return None;
    }
    let mut words = String::new();
    while let Some((index, letter)) = letters.next() {
        match letter {
            '\\' => words.push(match letters.next()?.1 {
                'n' => '\n',
                sign => sign,
            }),
            _ if letter == open => return Some((words, &text[index + 1..])),
            _ => words.push(letter),
        }
    }
    None
}

/// Words between two quotes and nothing else.
fn whole_quote(text: &str) -> Option<String> {
    let (words, rest) = quote(text)?;
    rest.trim().is_empty().then_some(words)
}

fn field_of(name: &str, line: usize) -> Result<FieldName, Fault> {
    FieldName::parse(name).map_err(|_| {
        let sentence = format!("names no field: {name}. Write it as in contact.first_name.");
        fault(line, sentence)
    })
}

/// What stands between `{{` and `}}`.
fn value_of(inner: &str, line: usize) -> Result<Value, Fault> {
    if let Some(words) = whole_quote(inner) {
        return Ok(Value::Said(words));
    }
    let (name, otherwise) = match inner.split_once('|') {
        Some((name, otherwise)) => (name.trim(), Some(otherwise.trim())),
        None => (inner, None),
    };
    let when_empty = match otherwise {
        None => None,
        Some("leave_out") => Some(WhenEmpty::LeaveOut),
        Some(default) => Some(WhenEmpty::Say(default_of(default, line)?)),
    };
    let field = field_of(name, line)?;
    Ok(Value::Field { field, when_empty })
}

/// The words of `default("…")`.
fn default_of(text: &str, line: usize) -> Result<String, Fault> {
    let inner = text.strip_prefix("default").map(str::trim_start);
    let inner = inner.and_then(|rest| rest.strip_prefix('(')?.strip_suffix(')'));
    inner
        .and_then(|inner| whole_quote(inner.trim()))
        .ok_or_else(|| {
            let sentence =
                format!("holds | {text}. Only | default(\"…\") and | leave_out are known here.");
            fault(line, sentence)
        })
}

fn condition_of(text: &str, line: usize) -> Result<Condition, Fault> {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.as_slice() {
        [name] => Ok(Condition::Known(field_of(name, line)?)),
        ["not", name] => Ok(Condition::NotKnown(field_of(name, line)?)),
        [name, "is", "yes"] => Ok(Condition::IsYes(field_of(name, line)?)),
        _ => {
            let sentence = format!(
                "has a condition that is not known here: {text}. Write a field, not and a field, or a field and is yes."
            );
            Err(fault(line, sentence))
        }
    }
}
