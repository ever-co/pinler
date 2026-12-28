// SPDX-License-Identifier: Apache-2.0
//! Writes HTML with the line ends of the Markdown it is made from.

use std::mem;

use super::source::line_at;
use crate::html::escape_html;

/// The HTML written so far, and what happens to the line ends of the Markdown that come next.
pub(super) struct Writer<'a> {
    html: String,
    /// The texts set aside while a part of the document is written on its own.
    aside: Vec<String>,
    /// The line end for the places where the Markdown has none.
    ending: &'a str,
    /// Whether markup was written last, and not text.
    pub(super) after_markup: bool,
    /// Whether line ends of the Markdown are left out until further notice.
    pub(super) drops_endings: bool,
    /// Whether the next one is left out.
    pub(super) drops_next_ending: bool,
}

impl<'a> Writer<'a> {
    pub(super) fn new(ending: &'a str) -> Self {
        Self {
            html: String::new(),
            aside: Vec::new(),
            ending,
            after_markup: false,
            drops_endings: false,
            drops_next_ending: false,
        }
    }

    /// Writes markup.
    pub(super) fn markup(&mut self, markup: &str) {
        self.after_markup = true;
        self.html.push_str(markup);
    }

    /// Writes text, escaped.
    pub(super) fn text(&mut self, text: &str) {
        self.raw(&escape_html(text));
    }

    fn raw(&mut self, html: &str) {
        self.after_markup = false;
        self.html.push_str(html);
    }

    /// Writes text of several lines, whose line ends are those of the Markdown.
    pub(super) fn lines(&mut self, text: &str) {
        let mut rest = text;
        while !rest.is_empty() {
            let (line, ending, after) = line_at(rest);
            if !line.is_empty() {
                self.text(line);
            }
            self.source_ending(ending);
            rest = after;
        }
    }

    /// Takes over a line end of the Markdown, unless it is one to leave out.
    pub(super) fn source_ending(&mut self, ending: &str) {
        if self.drops_endings || ending.is_empty() {
            return;
        }
        if mem::take(&mut self.drops_next_ending) {
            return;
        }
        self.raw(ending);
    }

    /// Adds a line end the Markdown does not have.
    pub(super) fn new_line(&mut self) {
        self.raw(self.ending);
    }

    /// Adds one unless the HTML is empty or at the start of a line.
    pub(super) fn new_line_if_needed(&mut self) {
        let needed = !self.html.is_empty() && !self.html.ends_with(['\r', '\n']);
        if needed {
            self.new_line();
        }
    }

    /// Where the next part will stand.
    pub(super) fn position(&self) -> usize {
        self.html.len()
    }

    /// Sets what is written aside, to write a part on its own.
    pub(super) fn set_aside(&mut self) {
        self.aside.push(mem::take(&mut self.html));
    }

    /// The part written on its own. What was set aside goes on.
    pub(super) fn part(&mut self) -> String {
        mem::replace(&mut self.html, self.aside.pop().unwrap_or_default())
    }

    pub(super) fn finish(self) -> String {
        self.html
    }
}
