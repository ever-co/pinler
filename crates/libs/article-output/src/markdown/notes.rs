// SPDX-License-Identifier: Apache-2.0
//! Notes: the numbers in the text, and the list of notes at its end.

use std::collections::HashMap;

use super::source::last_line_ending;
use super::writer::Writer;
use crate::address::percent_encoded;

/// The notes of a text while it is written.
#[derive(Default)]
pub(super) struct Notes<'a> {
    calls: Vec<Call<'a>>,
    texts: HashMap<&'a str, String>,
}

/// A note the text refers to.
struct Call<'a> {
    name: &'a str,
    times: usize,
}

const PARAGRAPH_END: &str = "</p>";

impl<'a> Notes<'a> {
    /// Keeps the HTML of a note. The first note of a name counts.
    pub(super) fn define(&mut self, name: &'a str, html: String) {
        self.texts.entry(name).or_insert(html);
    }

    /// The number that stands in the text for a note.
    pub(super) fn call(&mut self, name: &'a str) -> String {
        let known = self.calls.iter().position(|call| call.name == name);
        let index = known.unwrap_or_else(|| {
            self.calls.push(Call { name, times: 0 });
            self.calls.len() - 1
        });
        let call = &mut self.calls[index];
        call.times += 1;
        let anchor = percent_encoded(name);
        let again = repetition(call.times);
        let number = index + 1;
        format!(
            "<sup><a href=\"#user-content-fn-{anchor}\" id=\"user-content-fnref-{anchor}{again}\" \
             data-footnote-ref=\"\" aria-describedby=\"footnote-label\">{number}</a></sup>"
        )
    }

    /// Writes the notes the text refers to, in the order it does.
    pub(super) fn write_all(&self, writer: &mut Writer<'_>) {
        if self.calls.is_empty() {
            return;
        }
        writer.new_line_if_needed();
        writer.markup(
            "<section data-footnotes=\"\" class=\"footnotes\"><h2 id=\"footnote-label\" class=\"sr-only\">Footnotes</h2>",
        );
        writer.new_line_if_needed();
        writer.markup("<ol>");
        for (index, call) in self.calls.iter().enumerate() {
            let text = self.texts.get(call.name).map_or("", String::as_str);
            write_note(writer, call, index + 1, text);
        }
        writer.new_line_if_needed();
        writer.markup("</ol>");
        writer.new_line_if_needed();
        writer.markup("</section>");
    }
}

/// The links back stand at the end of the last paragraph of a note, or behind a note that ends with something else.
fn write_note(writer: &mut Writer<'_>, call: &Call<'_>, number: usize, text: &str) {
    let anchor = percent_encoded(call.name);
    let links: Vec<String> = (1..=call.times)
        .map(|time| link_back(&anchor, number, time))
        .collect();
    let links = links.join(" ");
    writer.new_line_if_needed();
    writer.markup(&format!("<li id=\"user-content-fn-{anchor}\">"));
    writer.new_line_if_needed();
    let ending = last_line_ending(text).unwrap_or_default();
    let body = &text[..text.len() - ending.len()];
    if let Some(open) = body.strip_suffix(PARAGRAPH_END) {
        writer.markup(&format!("{open} {links}{PARAGRAPH_END}{ending}"));
    } else {
        writer.markup(text);
        writer.new_line_if_needed();
        writer.markup(&links);
    }
    writer.new_line_if_needed();
    writer.markup("</li>");
}

fn link_back(anchor: &str, number: usize, time: usize) -> String {
    let again = repetition(time);
    let small = if time > 1 {
        format!("<sup>{time}</sup>")
    } else {
        String::new()
    };
    format!(
        "<a href=\"#user-content-fnref-{anchor}{again}\" data-footnote-backref=\"\" \
         aria-label=\"Back to reference {number}{again}\" class=\"data-footnote-backref\">\u{21a9}{small}</a>"
    )
}

/// What tells the second place a note is referred to from the first.
fn repetition(time: usize) -> String {
    if time > 1 {
        return format!("-{time}");
    }
    String::new()
}
