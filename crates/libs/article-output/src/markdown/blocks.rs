// SPDX-License-Identifier: Apache-2.0
//! Writes the blocks of a text: paragraphs, headings, lists, quotes and what stands alone.

use std::collections::HashMap;

use markdown::mdast::{Definition, Heading, List, Node};

use super::Paragraph;
use super::columns::{Lines, Margin, margin_of};
use super::notes::Notes;
use super::source::{Source, end_of, line_at, start_of};
use super::steps::{Step, steps};
use super::writer::Writer;

/// A text while its HTML is written.
pub(super) struct Page<'a> {
    pub(super) source: Source<'a>,
    pub(super) writer: Writer<'a>,
    /// The addresses given apart from the links that use them, by name.
    pub(super) definitions: HashMap<&'a str, &'a Definition>,
    pub(super) notes: Notes<'a>,
    /// For each list, quote and note around the current block, whether its paragraphs go without their tags.
    pub(super) tight: Vec<bool>,
    /// The quotes, list items and notes around the current block.
    pub(super) margins: Vec<Margin>,
    /// The list item that is a task whose box is not written yet.
    task: Option<&'a Node>,
    /// How many opening brackets of the current line of text are still without their closing one.
    pub(super) open_brackets: usize,
    /// Whether the next text starts a line.
    pub(super) at_line_start: bool,
    paragraphs: Vec<Paragraph>,
}

/// Writes a whole text, and tells where its direct paragraphs stand.
pub(super) fn render(text: &str, root: &Node) -> (String, Vec<Paragraph>) {
    let source = Source::new(text);
    let steps = steps(source, root);
    let mut page = Page {
        source,
        writer: Writer::new(source.first_line_ending()),
        definitions: definitions(&steps),
        notes: Notes::default(),
        tight: Vec::new(),
        margins: Vec::new(),
        task: None,
        open_brackets: 0,
        at_line_start: false,
        paragraphs: Vec::new(),
    };
    for step in &steps {
        page.step(step);
    }
    page.notes.write_all(&mut page.writer);
    (page.writer.finish(), page.paragraphs)
}

/// The first definition of a name counts.
fn definitions<'a>(steps: &[Step<'a>]) -> HashMap<&'a str, &'a Definition> {
    let mut found = HashMap::new();
    for step in steps {
        if let Step::Leaf(Node::Definition(definition)) = step {
            found
                .entry(definition.identifier.as_str())
                .or_insert(definition);
        }
    }
    found
}

impl<'a> Page<'a> {
    fn step(&mut self, step: &Step<'a>) {
        match step {
            Step::OpenList { list, loose } => self.open_list(list, *loose),
            Step::Open(node) => self.open(node),
            Step::Close(node) => self.close(node),
            Step::Leaf(node) => self.leaf(node),
            Step::IndentedCode(parts) => self.indented_code(parts),
            Step::LineEnding(ending) => self.writer.source_ending(ending),
        }
    }

    fn open(&mut self, node: &'a Node) {
        if !matches!(node, Node::List(_)) {
            let margin = margin_of(self.source, node, &self.margins);
            self.margins.push(margin);
        }
        match node {
            Node::ListItem(item) => {
                self.task = item.checked.map(|_| node);
                self.writer.new_line_if_needed();
                self.writer.markup("<li>");
                // An empty item gets no line end.
                self.writer.after_markup = false;
            }
            Node::Blockquote(_) => {
                self.tight.push(false);
                self.writer.new_line_if_needed();
                self.writer.markup("<blockquote>");
            }
            Node::FootnoteDefinition(_) => {
                self.tight.push(false);
                self.writer.set_aside();
            }
            _ => {}
        }
    }

    fn close(&mut self, node: &'a Node) {
        if !matches!(node, Node::List(_)) {
            self.margins.pop();
        }
        match node {
            Node::ListItem(_) => self.close_item(),
            Node::List(list) => {
                self.tight.pop();
                self.writer.new_line();
                self.writer
                    .markup(if list.ordered { "</ol>" } else { "</ul>" });
            }
            Node::Blockquote(_) => {
                self.tight.pop();
                self.writer.new_line_if_needed();
                self.writer.markup("</blockquote>");
                self.writer.drops_endings = false;
            }
            Node::FootnoteDefinition(definition) => {
                self.tight.pop();
                self.notes
                    .define(&definition.identifier, self.writer.part());
                self.writer.drops_next_ending = true;
                self.writer.after_markup = false;
            }
            _ => {}
        }
    }

    fn open_list(&mut self, list: &List, loose: bool) {
        self.tight.push(!loose);
        self.writer.new_line_if_needed();
        let tag = match list.start {
            Some(start) if start != 1 => format!("<ol start=\"{start}\">"),
            _ if list.ordered => "<ol>".to_owned(),
            _ => "<ul>".to_owned(),
        };
        self.writer.markup(&tag);
    }

    fn close_item(&mut self) {
        if self.writer.after_markup && !self.writer.drops_endings {
            self.writer.new_line_if_needed();
        }
        self.writer.markup("</li>");
        self.writer.drops_endings = false;
    }

    fn leaf(&mut self, node: &'a Node) {
        match node {
            Node::Paragraph(paragraph) => self.paragraph(node, &paragraph.children),
            Node::Heading(heading) => self.heading(node, heading),
            Node::Code(code) => self.fenced_code(node, code),
            Node::Html(html) => {
                let text = self.with_cut_tabs(node, &html.value, Lines::Html);
                self.writer.new_line_if_needed();
                self.writer.lines(&text);
            }
            Node::ThematicBreak(_) => {
                self.writer.new_line_if_needed();
                self.writer.markup("<hr />");
            }
            Node::Table(table) => self.table(table),
            // The old library left out the line ends behind a definition until the next paragraph, those inside a
            // block of code too. Sites keep pages written this way.
            Node::Definition(_) => self.writer.drops_endings = true,
            _ => {}
        }
    }

    fn paragraph(&mut self, node: &'a Node, children: &'a [Node]) {
        let tight = self.tight.last().is_some_and(|tight| *tight);
        self.writer.drops_endings = false;
        if tight {
            self.task_box(node);
            self.phrasing(children);
            self.writer.drops_endings = true;
            return;
        }
        self.writer.new_line_if_needed();
        let start = self.writer.position();
        self.writer.markup("<p>");
        self.task_box(node);
        self.phrasing(children);
        self.writer.markup("</p>");
        if self.tight.is_empty() {
            self.paragraphs.push(Paragraph {
                html: start..self.writer.position(),
                end: end_of(node).offset,
            });
        }
    }

    /// Writes the box of a task at the start of its first paragraph, with the space behind it.
    fn task_box(&mut self, paragraph: &Node) {
        let Some(item) = self.task.take() else {
            return;
        };
        let checked = matches!(item, Node::ListItem(item) if item.checked == Some(true));
        let state = if checked { "checked=\"\" " } else { "" };
        self.writer
            .markup(&format!("<input type=\"checkbox\" disabled=\"\" {state}/>"));
        // The tree leaves out the space behind the box, unless something else than text follows.
        let start = start_of(paragraph).offset;
        let before = self.source.between(start_of(item).offset, start);
        let Some((_, space)) = before.rsplit_once(']') else {
            return;
        };
        let (blank, ending, _) = line_at(space);
        self.writer
            .lines(if ending.is_empty() { blank } else { ending });
    }

    fn heading(&mut self, node: &'a Node, heading: &'a Heading) {
        let depth = heading.depth;
        let underlined = !self.source.of(node).starts_with('#');
        if underlined {
            self.writer.drops_endings = false;
        }
        self.writer.new_line_if_needed();
        self.writer.markup(&format!("<h{depth}>"));
        self.phrasing(&heading.children);
        self.writer.markup(&format!("</h{depth}>"));
    }
}
