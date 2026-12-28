// SPDX-License-Identifier: Apache-2.0
//! Tables for a person: aligned columns that fit the width of the screen.

use unicode_width::{UnicodeWidthChar as _, UnicodeWidthStr as _};

const GAP: &str = "  ";
const CUT: char = '…';
/// No column is cut below this width.
const NARROWEST: usize = 8;
/// A cell longer than this is cut even when nothing else asks for it.
const WIDEST: usize = 100;

/// Rows under headings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Table {
    columns: Vec<Column>,
    rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Column {
    heading: String,
    is_number: bool,
}

impl Table {
    /// A table with these headings. One that starts with `#` holds numbers, which stand to the right.
    pub(crate) fn new(headings: &[&str]) -> Self {
        let columns = headings.iter().map(|heading| Column {
            heading: heading.trim_start_matches('#').to_owned(),
            is_number: heading.starts_with('#'),
        });
        Self {
            columns: columns.collect(),
            rows: Vec::new(),
        }
    }

    /// Adds a row. Line breaks inside a cell become spaces.
    pub(crate) fn row(&mut self, cells: impl IntoIterator<Item = String>) {
        let mut cells: Vec<String> = cells.into_iter().map(|cell| one_line(&cell)).collect();
        cells.resize(self.columns.len(), String::new());
        self.rows.push(cells);
    }

    /// Whether it has no row.
    pub(crate) const fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The lines, the headings first. `screen` is the width to fit into; None lets every line be as long as it is.
    pub(crate) fn lines(&self, screen: Option<usize>) -> Vec<String> {
        let widths = self.widths(screen);
        let headings: Vec<String> = self
            .columns
            .iter()
            .map(|column| column.heading.to_uppercase())
            .collect();
        let all = std::iter::once(&headings).chain(&self.rows);
        all.map(|cells| self.line(cells, &widths)).collect()
    }

    fn line(&self, cells: &[String], widths: &[usize]) -> String {
        let mut line = String::new();
        for ((cell, column), width) in cells.iter().zip(&self.columns).zip(widths) {
            if !line.is_empty() {
                line.push_str(GAP);
            }
            let cell = cut(cell, *width);
            let space = " ".repeat(width.saturating_sub(cell.width()));
            if column.is_number {
                line.push_str(&space);
                line.push_str(&cell);
            } else {
                line.push_str(&cell);
                line.push_str(&space);
            }
        }
        line.truncate(line.trim_end().len());
        line
    }

    fn widths(&self, screen: Option<usize>) -> Vec<usize> {
        let mut widths: Vec<usize> = Vec::new();
        for (index, column) in self.columns.iter().enumerate() {
            let cells = self.rows.iter().map(|row| row[index].width());
            let widest = cells.max().unwrap_or_default();
            let wanted = widest.max(column.heading.width());
            widths.push(if screen.is_some() {
                wanted.min(WIDEST)
            } else {
                wanted
            });
        }
        if let Some(screen) = screen {
            shrink(&mut widths, screen);
        }
        widths
    }
}

/// Takes from the widest column until everything fits or nothing can be taken.
fn shrink(widths: &mut [usize], screen: usize) {
    let gaps = GAP.len() * widths.len().saturating_sub(1);
    while widths.iter().sum::<usize>() + gaps > screen {
        let Some(widest) = widths.iter_mut().max_by_key(|width| **width) else {
            return;
        };
        if *widest <= NARROWEST {
            return;
        }
        *widest -= 1;
    }
}

/// The text in at most `width` places, with a mark when something was left out.
pub(crate) fn cut(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_owned();
    }
    let mut kept = String::new();
    let mut used = 0;
    for letter in text.chars() {
        let takes = letter.width().unwrap_or_default();
        if used + takes + 1 > width {
            break;
        }
        used += takes;
        kept.push(letter);
    }
    kept.push(CUT);
    kept
}

/// The text on one line, without anything a terminal would act on.
pub(crate) fn one_line(text: &str) -> String {
    let words = text.split(|letter: char| letter.is_whitespace() || letter.is_control());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// A text of several lines without anything a terminal would act on, line breaks and tabs aside.
pub(crate) fn harmless(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_control() || matches!(letter, '\n' | '\t'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        let mut table = Table::new(&["Keyword", "#Volume"]);
        table.row(["crm for salons".to_owned(), "1200".to_owned()]);
        table.row(["crm".to_owned(), "9".to_owned()]);
        table
    }

    #[test]
    fn columns_are_aligned_and_numbers_stand_to_the_right() {
        assert_eq!(
            table().lines(None),
            [
                "KEYWORD         VOLUME",
                "crm for salons    1200",
                "crm                  9",
            ]
        );
    }

    #[test]
    fn a_narrow_screen_cuts_the_widest_column() {
        let lines = table().lines(Some(18));
        assert_eq!(lines[1], "crm for s…    1200");
        assert!(lines.iter().all(|line| line.width() <= 18));
    }

    #[test]
    fn wide_letters_count_twice() {
        assert_eq!(cut("日本語の記事", 7), "日本語…");
        assert_eq!(cut("short", 5), "short");
    }

    #[test]
    fn a_cell_cannot_move_the_cursor() {
        assert_eq!(one_line("two\nlines \u{1b}[31mred"), "two lines [31mred");
        assert_eq!(harmless("a\u{1b}[2J\nb"), "a[2J\nb");
    }
}
