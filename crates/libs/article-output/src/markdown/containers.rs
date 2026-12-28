// SPDX-License-Identifier: Apache-2.0
//! The quotes and list items a line stands in, as far as [`super::cost`] needs them.

use super::columns::column_behind;

const BLANKS: [char; 2] = [' ', '\t'];
/// A block that starts further to the right is none.
const MOST_INDENT: usize = 3;
/// One line of this depth is more work than an article may be, so nobody needs to know how much deeper it goes.
const DEEPEST: usize = 1_300;
/// The widest blank between the marker of an item and its text.
const WIDEST_BLANK: usize = 4;

/// The quotes and list items that are open.
#[derive(Default)]
pub(super) struct Containers {
    quotes: usize,
    /// The columns the texts of the items start at, behind the last quote. Each is further to the right than the one
    /// before it.
    items: Vec<usize>,
}

/// What a line holds behind its markers.
pub(super) struct Entered<'a> {
    pub(super) text: &'a str,
    /// How many items start in the line.
    pub(super) new_items: usize,
    /// Whether the text stands far enough to the left to start a block.
    pub(super) can_start_block: bool,
}

impl Containers {
    /// How many quotes and items are open.
    pub(super) fn depth(&self) -> (usize, usize) {
        (self.quotes, self.items.len())
    }

    /// Reads the markers of a line, and closes the items it does not stand in.
    pub(super) fn enter<'a>(&mut self, line: &'a str) -> Entered<'a> {
        let line = self.behind_quotes(line);
        let mut text = line.trim_start_matches(BLANKS);
        // Goes on with the line, since a line can hold very many markers.
        let mut start = column_behind(0, &line[..line.len() - text.len()]);
        let mut new_items = 0;
        // A number goes on with a list, but only 1 ends a paragraph.
        let mut follows_item = self.items.last().is_some_and(|item| *item > start);
        loop {
            self.close_behind(start);
            let can_start_block = start - self.items.last().unwrap_or(&0) <= MOST_INDENT;
            let can_go_on = can_start_block && self.items.len() < DEEPEST;
            let marker = marker(text).filter(|marker| can_go_on && (marker.first || follows_item));
            let Some(marker) = marker else {
                return Entered {
                    text,
                    new_items,
                    can_start_block,
                };
            };
            let (mark, behind) = text.split_at(marker.length);
            let (blank, content) = behind.split_at(marker.blank);
            let end = column_behind(start, mark);
            let next = column_behind(end, blank);
            let wide = next - end > WIDEST_BLANK;
            self.items.push(if wide { end + 1 } else { next });
            text = content;
            start = next;
            new_items += 1;
            follows_item = true;
        }
    }

    /// Closes the items whose text starts further to the right.
    fn close_behind(&mut self, column: usize) {
        while self.items.pop_if(|item| *item > column).is_some() {}
    }

    fn behind_quotes<'a>(&mut self, line: &'a str) -> &'a str {
        let text = line.trim_start_matches([' ', '\t', '>']);
        let (margin, _) = line.split_at(line.len() - text.len());
        let quotes = margin.matches('>').count();
        if quotes != self.quotes {
            self.items.clear();
            self.quotes = quotes;
        }
        &line[margin.rfind('>').map_or(0, |at| at + 1)..]
    }
}

/// The marker of a list item with text behind it.
struct Marker {
    length: usize,
    blank: usize,
    /// Whether it can be the first one of a list right behind a paragraph.
    first: bool,
}

fn marker(text: &str) -> Option<Marker> {
    let behind = text.trim_start_matches(|one: char| one.is_ascii_digit());
    let number = &text[..text.len() - behind.len()];
    let marks: &[char] = if number.is_empty() {
        &['-', '+', '*']
    } else {
        &['.', ')']
    };
    let behind = behind.strip_prefix(marks)?;
    let content = behind.trim_start_matches(BLANKS);
    let blank = behind.len() - content.len();
    (blank > 0 && !content.is_empty()).then(|| Marker {
        length: text.len() - behind.len(),
        blank,
        first: number.is_empty() || number == "1",
    })
}
