// SPDX-License-Identifier: Apache-2.0
//! Writes blocks of code.

use markdown::mdast::{Code, Node};

use super::blocks::Page;
use super::columns::Lines;
use super::source::{Source, end_of, last_line_ending, line_at, line_endings, start_of};
use crate::html::escape_html;

/// The lines of a fenced block that its tree does not keep: the ends of the first and the last line, and the closing
/// fence.
struct Fence<'a> {
    first_ending: &'a str,
    last_ending: &'a str,
    closed: bool,
}

impl<'a> Fence<'a> {
    fn read(source: &'a str, lines: usize, value: &str) -> Self {
        let (_, first_ending, _) = line_at(source);
        let kept = line_endings(value).count() + usize::from(!first_ending.is_empty());
        let last_line = source
            .rfind(['\r', '\n'])
            .map_or("", |at| &source[at + 1..]);
        let before_last_line = &source[..source.len() - last_line.len()];
        let last_ending = if lines > kept {
            last_line_ending(before_last_line).unwrap_or_default()
        } else {
            ""
        };
        let last_line = last_line.trim_end();
        let ends_with_fence = last_line.ends_with("```") || last_line.ends_with("~~~");
        // A line that only looks like the closing fence is part of the code.
        let in_code = !value.is_empty() && last_ending.is_empty();
        Self {
            first_ending,
            last_ending,
            closed: ends_with_fence && !in_code,
        }
    }
}

/// Whether a block is code that starts with a fence and has none at its end.
pub(super) fn is_unclosed_fence(source: Source<'_>, node: &Node) -> bool {
    let Node::Code(code) = node else {
        return false;
    };
    let lines = end_of(node).line - start_of(node).line;
    let whole = source.of(node);
    whole.starts_with(['`', '~']) && !Fence::read(whole, lines, &code.value).closed
}

impl<'a> Page<'a> {
    pub(super) fn indented_code(&mut self, parts: &'a [Node]) {
        self.writer.new_line_if_needed();
        self.writer.markup("<pre><code>");
        let mut end = None;
        for part in parts {
            let between = end.map_or("", |end| self.source.between(end, start_of(part).offset));
            for ending in line_endings(between) {
                self.writer.source_ending(ending);
            }
            end = Some(end_of(part).offset);
            let Node::Code(code) = part else {
                continue;
            };
            let text = self.with_cut_tabs(part, &code.value, Lines::IndentedCode);
            self.writer.lines(&text);
            // The tree leaves the last line end out, which shows when the code ends with empty lines.
            if last_line_ending(&text).is_some() {
                self.writer.new_line();
            }
        }
        self.writer.new_line_if_needed();
        self.writer.markup("</code></pre>");
        self.writer.drops_next_ending = false;
    }

    pub(super) fn fenced_code(&mut self, node: &'a Node, code: &'a Code) {
        let lines = end_of(node).line - start_of(node).line;
        let fence = Fence::read(self.source.of(node), lines, &code.value);
        let text = self.with_cut_tabs(node, &code.value, Lines::FencedCode);
        let language = code.lang.as_deref().map(escape_html);
        let class = language.map(|language| format!(" class=\"language-{language}\""));
        self.writer.new_line_if_needed();
        self.writer
            .markup(&format!("<pre><code{}>", class.unwrap_or_default()));
        self.writer.drops_next_ending = true;
        self.writer.source_ending(fence.first_ending);
        self.writer.lines(&text);
        self.writer.source_ending(fence.last_ending);
        let in_container = !self.tight.is_empty();
        if !fence.closed && in_container && !self.writer.after_markup {
            self.writer.new_line();
        }
        let holds_text = text.contains(|one| !matches!(one, '\r' | '\n'));
        if holds_text {
            self.writer.new_line_if_needed();
        }
        self.writer.markup("</code></pre>");
        if !fence.closed {
            self.writer.new_line_if_needed();
        }
        // Code without its closing fence takes in the rest of the text, the last line end too.
        self.writer.drops_next_ending = !fence.closed && !in_container;
    }
}
