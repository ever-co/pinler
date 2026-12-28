// SPDX-License-Identifier: Apache-2.0
//! An answer cleaned for reading. Markup, link targets, footnote marks and tags are taken out, tables become rows of
//! cells, and each character kept knows its place in the stored text, so a passage found in the cleaned text points
//! at the stored one.
//!
//! The cleaned text keeps one line for each line of the answer that holds words. A line knows whether it was a
//! heading, a row of a table, an item of a list or plain text, because a passage stops where a heading or a row starts.

/// What a line of the answer was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Plain text.
    Text,
    /// A heading.
    Heading,
    /// A row of a table.
    TableRow,
    /// An item of a list.
    ListItem,
}

/// A line of the cleaned text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    /// Its first character in the cleaned text.
    pub start: usize,
    /// After its last character.
    pub end: usize,
    /// What it was.
    pub kind: LineKind,
}

/// An answer cleaned for reading, with the way back to the stored text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleaned {
    chars: Vec<char>,
    places: Vec<usize>,
    lines: Vec<Line>,
}

/// Named characters an answer may write as entities.
const ENTITIES: [(&str, char); 7] = [
    ("&amp;", '&'),
    ("&lt;", '<'),
    ("&gt;", '>'),
    ("&quot;", '"'),
    ("&#39;", '\''),
    ("&apos;", '\''),
    ("&nbsp;", ' '),
];

/// What one line of the answer becomes.
struct Building {
    chars: Vec<char>,
    places: Vec<usize>,
}

impl Building {
    fn push(&mut self, character: char, place: usize) {
        let space = character.is_whitespace();
        let after_space = self.chars.last().is_none_or(|last| *last == ' ');
        if space && after_space {
            return;
        }
        self.chars.push(if space { ' ' } else { character });
        self.places.push(place);
    }

    fn trimmed(mut self) -> Self {
        while self.chars.last() == Some(&' ') {
            self.chars.pop();
            self.places.pop();
        }
        self
    }
}

impl Cleaned {
    /// The cleaned text.
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// The characters of the cleaned text.
    pub fn chars(&self) -> &[char] {
        &self.chars
    }

    /// Its lines, in order.
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// The place in the stored text, in characters, of the cleaned characters from `start` to before `end`.
    pub fn stored(&self, start: usize, end: usize) -> (usize, usize) {
        let first = self.places.get(start).copied().unwrap_or_default();
        let last = end
            .checked_sub(1)
            .and_then(|place| self.places.get(place))
            .map_or(first, |place| place + 1);
        (first, last.max(first))
    }

    /// The cleaned characters from `start` to before `end`, on one line.
    pub fn slice(&self, start: usize, end: usize) -> String {
        let end = end.min(self.chars.len());
        let start = start.min(end);
        self.chars[start..end]
            .iter()
            .map(|character| if *character == '\n' { ' ' } else { *character })
            .collect()
    }
}

/// Cleans a stored answer.
pub fn clean(stored: &str) -> Cleaned {
    let all: Vec<char> = stored.chars().collect();
    let mut cleaned = Cleaned {
        chars: Vec::new(),
        places: Vec::new(),
        lines: Vec::new(),
    };
    let mut start = 0;
    while start <= all.len() {
        let end = all[start..]
            .iter()
            .position(|character| *character == '\n')
            .map_or(all.len(), |offset| start + offset);
        if let Some((kind, line)) = line_of(&all, start, end) {
            if !cleaned.chars.is_empty() {
                cleaned.chars.push('\n');
                cleaned.places.push(start.saturating_sub(1));
            }
            let first = cleaned.chars.len();
            cleaned.chars.extend(line.chars);
            cleaned.places.extend(line.places);
            let last = cleaned.chars.len();
            cleaned.lines.push(Line {
                start: first,
                end: last,
                kind,
            });
        }
        start = end + 1;
    }
    cleaned
}

/// The place after the spaces from `start`.
fn after_spaces(all: &[char], start: usize, end: usize) -> usize {
    (start..end)
        .find(|place| !matches!(all[*place], ' ' | '\t'))
        .unwrap_or(end)
}

/// Whether a line is only the rule under the head of a table, such as `|---|:--:|`.
fn table_rule(all: &[char], start: usize, end: usize) -> bool {
    all[start..end]
        .iter()
        .all(|character| matches!(character, '|' | '-' | ':' | ' ' | '\t'))
}

/// The marker of a list item at `start`, and where the item's words begin.
fn list_marker(all: &[char], start: usize, end: usize) -> Option<usize> {
    let first = *all.get(start)?;
    if matches!(first, '-' | '*' | '+' | '•') && all.get(start + 1) == Some(&' ') && start + 1 < end
    {
        return Some(start + 2);
    }
    let digits = (start..end)
        .take_while(|place| all[*place].is_ascii_digit())
        .count();
    let after = start + digits;
    let marked = (1..=3).contains(&digits)
        && matches!(all.get(after), Some('.' | ')'))
        && all.get(after + 1) == Some(&' ');
    marked.then_some(after + 2)
}

/// What a line becomes, or nothing for a line without words.
fn line_of(all: &[char], start: usize, end: usize) -> Option<(LineKind, Building)> {
    let mut from = after_spaces(all, start, end);
    while all.get(from) == Some(&'>') && from < end {
        from = after_spaces(all, from + 1, end);
    }
    let fence = all[from..end].starts_with(&['`', '`', '`'])
        || all[from..end].starts_with(&['~', '~', '~']);
    if fence || from == end {
        return None;
    }
    let hashes = (from..end).take_while(|place| all[*place] == '#').count();
    let (kind, words) = if (1..=6).contains(&hashes) && all.get(from + hashes) == Some(&' ') {
        (LineKind::Heading, from + hashes + 1)
    } else if all[from] == '|' {
        if table_rule(all, from, end) {
            return None;
        }
        (LineKind::TableRow, from + 1)
    } else if let Some(words) = list_marker(all, from, end) {
        (LineKind::ListItem, words)
    } else {
        (LineKind::Text, from)
    };
    let mut line = Building {
        chars: Vec::new(),
        places: Vec::new(),
    };
    inline(all, words, end, kind == LineKind::TableRow, &mut line);
    if kind == LineKind::Heading {
        while line.chars.last() == Some(&'#') || line.chars.last() == Some(&' ') {
            line.chars.pop();
            line.places.pop();
        }
    }
    let line = line.trimmed();
    let mut line = line;
    if kind == LineKind::TableRow {
        while line.chars.last() == Some(&'|') || line.chars.last() == Some(&' ') {
            line.chars.pop();
            line.places.pop();
        }
    }
    let words = line
        .chars
        .iter()
        .any(|character| character.is_alphanumeric());
    words.then_some((kind, line))
}

/// Where the `close` that ends what opens at `open` stands, on the same line.
fn closing(all: &[char], open: usize, end: usize, close: char) -> Option<usize> {
    (open + 1..end).find(|place| all[*place] == close)
}

/// A link `[words](target)` at `start`: the end of its words and the place after its target.
fn link(all: &[char], start: usize, end: usize) -> Option<(usize, usize)> {
    let words_end = closing(all, start, end, ']')?;
    if all.get(words_end + 1) != Some(&'(') {
        return None;
    }
    let target_end = closing(all, words_end + 1, end, ')')?;
    Some((words_end, target_end + 1))
}

/// A footnote mark such as `[3]` or `[^3]` at `start`: the place after it.
fn footnote(all: &[char], start: usize, end: usize) -> Option<usize> {
    let close = closing(all, start, end, ']')?;
    let inside = &all[start + 1..close];
    let digits = inside.strip_prefix(&['^']).unwrap_or(inside);
    let only_digits = !digits.is_empty() && digits.iter().all(char::is_ascii_digit);
    only_digits.then_some(close + 1)
}

/// A tag such as `<br>` or `</b>` at `start`: the place after it.
fn tag(all: &[char], start: usize, end: usize) -> Option<usize> {
    let next = *all.get(start + 1)?;
    if !(next.is_ascii_alphabetic() || next == '/') {
        return None;
    }
    let close = closing(all, start, end, '>')?;
    let inside: String = all[start + 1..close].iter().collect();
    let web = inside.starts_with("http://") || inside.starts_with("https://");
    (!web).then_some(close + 1)
}

/// A web address written as `<https://...>` at `start`: where it closes.
fn autolink(all: &[char], start: usize, end: usize) -> Option<usize> {
    let close = closing(all, start, end, '>')?;
    let inside: String = all[start + 1..close].iter().collect();
    let web = inside.starts_with("http://") || inside.starts_with("https://");
    web.then_some(close)
}

/// An entity such as `&amp;` at `start`: the character and the place after it.
fn entity(all: &[char], start: usize, end: usize) -> Option<(char, usize)> {
    ENTITIES.iter().find_map(|(written, character)| {
        let length = written.chars().count();
        let stop = start + length;
        let same = stop <= end && all[start..stop].iter().copied().eq(written.chars());
        same.then_some((*character, stop))
    })
}

/// Whether a `_` at `place` stands between two letters or digits, as in a name, and is kept.
fn inner_underscore(all: &[char], place: usize) -> bool {
    let before = place
        .checked_sub(1)
        .and_then(|before| all.get(before))
        .is_some_and(|character| character.is_alphanumeric());
    let after = all
        .get(place + 1)
        .is_some_and(|character| character.is_alphanumeric());
    before && after
}

/// The words of a line from `start` to before `end`, without markup.
fn inline(all: &[char], start: usize, end: usize, table: bool, line: &mut Building) {
    let mut place = start;
    while place < end {
        let character = all[place];
        match character {
            '!' if all.get(place + 1) == Some(&'[') => {
                if let Some((words_end, after)) = link(all, place + 1, end) {
                    inline(all, place + 2, words_end, table, line);
                    place = after;
                } else {
                    line.push(character, place);
                    place += 1;
                }
            }
            '[' => {
                if let Some(after) = footnote(all, place, end) {
                    let mark_follows = all
                        .get(after)
                        .is_some_and(|next| !next.is_alphanumeric() && !next.is_whitespace());
                    if mark_follows && line.chars.last() == Some(&' ') {
                        line.chars.pop();
                        line.places.pop();
                    }
                    place = after;
                } else if let Some((words_end, after)) = link(all, place, end) {
                    inline(all, place + 1, words_end, table, line);
                    place = after;
                } else {
                    line.push(character, place);
                    place += 1;
                }
            }
            '<' => {
                if let Some(after) = tag(all, place, end) {
                    line.push(' ', place);
                    place = after;
                } else if let Some(close) = autolink(all, place, end) {
                    inline(all, place + 1, close, table, line);
                    place = close + 1;
                } else {
                    line.push(character, place);
                    place += 1;
                }
            }
            '&' => {
                if let Some((decoded, after)) = entity(all, place, end) {
                    line.push(decoded, place);
                    place = after;
                } else {
                    line.push(character, place);
                    place += 1;
                }
            }
            '\\' if all.get(place + 1).is_some_and(char::is_ascii_punctuation) => {
                line.push(all[place + 1], place + 1);
                place += 2;
            }
            '*' | '`' => place += 1,
            '~' if all.get(place + 1) == Some(&'~') => place += 2,
            '_' if !inner_underscore(all, place) => place += 1,
            '|' if table => {
                line.push(' ', place);
                line.push('|', place);
                line.push(' ', place);
                place += 1;
            }
            _ => {
                line.push(character, place);
                place += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(cleaned: &Cleaned) -> Vec<LineKind> {
        cleaned.lines().iter().map(|line| line.kind).collect()
    }

    #[test]
    fn markup_goes_and_each_character_points_at_the_stored_one() {
        let stored = "## Best **tools**\n\n- [Acme Booking](https://acme.test/x) takes deposits [2].\n\
                      | Tool | Price |\n|---|---|\n| Birch &amp; Co | 9 |";
        let cleaned = clean(stored);
        assert_eq!(
            cleaned.text(),
            "Best tools\nAcme Booking takes deposits.\nTool | Price\nBirch & Co | 9"
        );
        assert_eq!(
            kinds(&cleaned),
            [
                LineKind::Heading,
                LineKind::ListItem,
                LineKind::TableRow,
                LineKind::TableRow
            ]
        );
        let text = cleaned.text();
        let at = text
            .chars()
            .position(|character| character == 'A')
            .unwrap_or_default();
        let (start, end) = cleaned.stored(at, at + "Acme Booking".chars().count());
        let back: String = stored.chars().skip(start).take(end - start).collect();
        assert_eq!(back, "Acme Booking");
    }

    #[test]
    fn a_stored_place_counts_characters_not_bytes() {
        let stored = "Für Salons: **Acme** ist gut.";
        let cleaned = clean(stored);
        assert_eq!(cleaned.text(), "Für Salons: Acme ist gut.");
        let (start, end) = cleaned.stored(12, 16);
        let back: String = stored.chars().skip(start).take(end - start).collect();
        assert_eq!(back, "Acme");
    }
}
