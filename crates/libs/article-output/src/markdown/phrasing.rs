// SPDX-License-Identifier: Apache-2.0
//! Writes what stands inside a line: text, emphasis, code, links and pictures.

use std::borrow::Cow;
use std::{mem, slice};

use markdown::mdast::{Link, Node, Text};

use super::blocks::Page;
use super::source::{last_line_ending, line_at};
use crate::address::{link_address, percent_encoded, picture_address};
use crate::html::escape_html;

/// Marked text that is being written.
struct Open<'a> {
    children: slice::Iter<'a, Node>,
    end: &'static str,
}

impl<'a> Page<'a> {
    /// Writes the content of a paragraph, a heading or a cell.
    pub(super) fn phrasing(&mut self, children: &'a [Node]) {
        self.open_brackets = 0;
        self.at_line_start = true;
        let mut open = vec![Open {
            children: children.iter(),
            end: "",
        }];
        while let Some(current) = open.last_mut() {
            if let Some(node) = current.children.next() {
                open.extend(self.inline(node));
                continue;
            }
            self.close_inline(current.end);
            open.pop();
        }
    }

    /// Writes one node. Marked text that holds other nodes comes back opened.
    fn inline(&mut self, node: &'a Node) -> Option<Open<'a>> {
        let is_break = matches!(node, Node::Break(_));
        let at_line_start = mem::replace(&mut self.at_line_start, is_break);
        match node {
            Node::Text(text) => self.words(node, text, at_line_start),
            Node::Emphasis(inner) => {
                return Some(self.open_inline("<em>", "</em>", &inner.children));
            }
            Node::Strong(inner) => {
                return Some(self.open_inline("<strong>", "</strong>", &inner.children));
            }
            Node::Delete(inner) => {
                return Some(self.open_inline("<del>", "</del>", &inner.children));
            }
            Node::InlineCode(code) => {
                self.writer.markup("<code>");
                self.writer.text(&code_in_one_line(&code.value));
                self.writer.markup("</code>");
            }
            Node::Break(_) => {
                self.writer.markup("<br />");
                let ending = last_line_ending(self.source.of(node));
                self.writer.source_ending(ending.unwrap_or_default());
            }
            Node::Html(html) => self.writer.lines(&html.value),
            Node::Image(image) => self.picture(&image.url, image.title.as_deref(), &image.alt),
            Node::ImageReference(image) => {
                let (url, title) = self.defined(&image.identifier);
                self.picture(url, title, &image.alt);
            }
            Node::Link(link) if self.is_literal(node) => self.literal_link(link),
            Node::Link(link) => {
                let tag = link_tag(&link.url, link.title.as_deref());
                return Some(self.open_link(&tag, &link.children));
            }
            Node::LinkReference(link) => {
                let (url, title) = self.defined(&link.identifier);
                return Some(self.open_link(&link_tag(url, title), &link.children));
            }
            Node::FootnoteReference(reference) => {
                let number = self.notes.call(&reference.identifier);
                self.writer.markup(&number);
            }
            _ => {}
        }
        None
    }

    fn open_inline(&mut self, tag: &str, end: &'static str, children: &'a [Node]) -> Open<'a> {
        self.writer.markup(tag);
        let children = children.iter();
        Open { children, end }
    }

    fn open_link(&mut self, tag: &str, children: &'a [Node]) -> Open<'a> {
        self.open_brackets += 1;
        self.open_inline(tag, LINK_END, children)
    }

    fn close_inline(&mut self, end: &'static str) {
        if end == LINK_END {
            self.open_brackets = self.open_brackets.saturating_sub(1);
        }
        if !end.is_empty() {
            self.writer.markup(end);
        }
    }

    fn words(&mut self, node: &Node, text: &Text, at_line_start: bool) {
        let source = self.source.of(node);
        self.count_brackets(source);
        if source.contains('\t') {
            self.words_with_tabs(source, &text.value, at_line_start);
        } else {
            self.writer.lines(&text.value);
        }
    }

    /// The tree keeps a tab behind the marker of a quote or behind a box, which is no part of the text.
    fn words_with_tabs(&mut self, source: &str, text: &str, at_line_start: bool) {
        let (mut source, mut rest, mut in_margin) = (source, text, at_line_start);
        while !rest.is_empty() {
            let (source_line, _, source_after) = line_at(source);
            let (line, ending, after) = line_at(rest);
            let content = source_line.trim_start_matches([' ', '\t', '>']);
            // A blank written as `&#9;` is one the text wants.
            let line = if in_margin && !content.starts_with('&') {
                line.trim_start_matches([' ', '\t'])
            } else {
                line
            };
            self.writer.lines(line);
            self.writer.source_ending(ending);
            in_margin = true;
            source = source_after;
            rest = after;
        }
    }

    /// Counts the brackets of a text that no backslash stands before.
    fn count_brackets(&mut self, source: &str) {
        let mut bytes = source.bytes();
        while let Some(byte) = bytes.next() {
            match byte {
                b'\\' => {
                    bytes.next();
                }
                b'[' => self.open_brackets += 1,
                b']' => self.open_brackets = self.open_brackets.saturating_sub(1),
                _ => {}
            }
        }
    }

    fn defined(&self, name: &str) -> (&'a str, Option<&'a str>) {
        let definition = self.definitions.get(name);
        definition.map_or(("", None), |found| {
            (found.url.as_str(), found.title.as_deref())
        })
    }

    fn picture(&mut self, url: &str, title: Option<&str>, alt: &str) {
        let address = picture_address(url);
        let title = title_attribute(title);
        let alt = escape_html(alt);
        self.writer
            .markup(&format!("<img src=\"{address}\" alt=\"{alt}\"{title} />"));
    }

    /// Whether a link is an address that stands in the text as it is, without brackets around it.
    fn is_literal(&self, node: &Node) -> bool {
        !self.source.of(node).starts_with(['[', '<'])
    }

    /// Such an address is no link while a bracket before it is still open.
    fn literal_link(&mut self, link: &Link) {
        let written: String = link.children.iter().map(ToString::to_string).collect();
        if self.open_brackets > 0 {
            self.writer.text(&written);
            return;
        }
        let Some((scheme, address)) = mail_address(&written) else {
            self.anchor(&link.url, &written);
            return;
        };
        // The scheme before a mail address is no part of its link.
        let (address, rest) = address.split_at(mail_length(address));
        self.writer.text(scheme);
        self.anchor(&format!("mailto:{address}"), address);
        if !rest.is_empty() {
            self.writer.text(rest);
        }
    }

    fn anchor(&mut self, url: &str, text: &str) {
        self.writer
            .markup(&format!("<a href=\"{}\">", percent_encoded(url)));
        self.writer.text(text);
        self.writer.markup(LINK_END);
    }
}

const LINK_END: &str = "</a>";

/// Code inside a text: a line end in it reads as a space, and one space next to each mark is not part of it. The tree
/// has taken those away that are no line end.
fn code_in_one_line(code: &str) -> Cow<'_, str> {
    if !code.contains(['\r', '\n']) {
        return Cow::Borrowed(code);
    }
    let line = code.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let edge = code.starts_with(['\r', '\n']) || code.ends_with(['\r', '\n']);
    let inner = line
        .strip_prefix(' ')
        .and_then(|line| line.strip_suffix(' '));
    match inner {
        Some(inner) if edge && !line.trim_matches(' ').is_empty() => Cow::Owned(inner.to_owned()),
        _ => Cow::Owned(line),
    }
}

fn link_tag(url: &str, title: Option<&str>) -> String {
    let address = link_address(url);
    let title = title_attribute(title);
    format!("<a href=\"{address}\"{title}>")
}

fn title_attribute(title: Option<&str>) -> String {
    match title {
        Some(title) if !title.is_empty() => format!(" title=\"{}\"", escape_html(title)),
        _ => String::new(),
    }
}

/// Splits a mail address with its scheme in two.
fn mail_address(text: &str) -> Option<(&str, &str)> {
    let colon = text.find(':')?;
    let (scheme, address) = text.split_at(colon + 1);
    let mail = scheme.eq_ignore_ascii_case("mailto:") || scheme.eq_ignore_ascii_case("xmpp:");
    mail.then_some((scheme, address))
}

/// How much of a text is a mail address: it ends with the letters, digits, dots, hyphens and underscores behind the `@`.
fn mail_length(text: &str) -> usize {
    let at = text.find('@').map_or(0, |at| at + 1);
    let in_domain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_');
    at + text[at..]
        .bytes()
        .take_while(|byte| in_domain(*byte))
        .count()
}
