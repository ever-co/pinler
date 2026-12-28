// SPDX-License-Identifier: Apache-2.0
//! What the program shows: a result on the standard output, everything else on the standard error.

use std::fmt::Display;
use std::io::{self, ErrorKind, IsTerminal as _, Write};

use serde_json::Value;

use super::failure::{Failure, Outcome};
use super::hide::hidden;
use super::table::{Table, harmless, one_line};

const BOLD: &str = "\u{1b}[1m";
const DIM: &str = "\u{1b}[2m";
const RED: &str = "\u{1b}[31m";
const PLAIN: &str = "\u{1b}[0m";

/// The form of a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// Words and tables.
    Table,
    /// One JSON document.
    Json,
    /// One JSON document per line, for long lists.
    Lines,
    /// The ids, one per line.
    Quiet,
}

/// One piece of a result for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Block {
    /// A heading, with an empty line before it unless it is the first.
    Heading(String),
    /// A line.
    Line(String),
    /// Names with their values.
    Facts(Vec<(String, String)>),
    /// A table.
    Table(Table),
    /// A text as it came, over several lines.
    Text(String),
    /// An empty line.
    Gap,
}

/// A result in every form.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Report {
    /// The document for `--json`.
    pub(crate) data: Value,
    /// The entries for `--jsonl`. None: the document is the one line.
    pub(crate) entries: Option<Vec<Value>>,
    /// The ids for `--quiet`.
    pub(crate) ids: Vec<String>,
    /// The blocks for a person.
    pub(crate) blocks: Vec<Block>,
}

impl Report {
    /// A result of one document.
    pub(crate) fn of(data: Value) -> Self {
        Self {
            data,
            ..Self::default()
        }
    }

    /// A result of a list, whose entries carry ids under `id`.
    pub(crate) fn list(entries: Vec<Value>) -> Self {
        let ids = entries.iter().filter_map(|entry| entry.get("id")?.as_str());
        Self {
            ids: ids.map(str::to_owned).collect(),
            data: Value::Array(entries.clone()),
            entries: Some(entries),
            blocks: Vec::new(),
        }
    }

    /// Sets the one id.
    pub(crate) fn id(mut self, id: impl Into<String>) -> Self {
        self.ids = vec![id.into()];
        self
    }

    /// Adds a block.
    pub(crate) fn block(mut self, block: Block) -> Self {
        self.blocks.push(block);
        self
    }

    /// Adds a line.
    pub(crate) fn line(self, text: impl Into<String>) -> Self {
        self.block(Block::Line(text.into()))
    }

    /// Adds a heading.
    pub(crate) fn heading(self, text: impl Into<String>) -> Self {
        self.block(Block::Heading(text.into()))
    }

    /// Adds names with their values.
    pub(crate) fn facts<const N: usize>(self, facts: [(&str, String); N]) -> Self {
        let facts = facts.map(|(name, value)| (name.to_owned(), value));
        self.block(Block::Facts(facts.into()))
    }
}

/// The screen of this run.
#[derive(Debug, Clone)]
pub(crate) struct Screen {
    /// The form of results.
    pub(crate) format: Format,
    /// Whether failures are written as a document.
    pub(crate) failures_as_json: bool,
    /// The width of the terminal. None: the output is no terminal.
    width: Option<usize>,
    /// The key in use, which never appears.
    key: Option<String>,
}

impl Screen {
    /// The screen for what the person asked. Without a wish it is words on a terminal and JSON elsewhere.
    pub(crate) fn new(asked: Option<Format>) -> Self {
        let is_terminal = io::stdout().is_terminal();
        let usual = if is_terminal {
            Format::Table
        } else {
            Format::Json
        };
        let format = asked.unwrap_or(usual);
        let is_for_program = matches!(format, Format::Json | Format::Lines);
        let is_read = asked.is_none() && io::stderr().is_terminal();
        let width = terminal_size::terminal_size().map(|(width, _)| usize::from(width.0));
        Self {
            format,
            failures_as_json: is_for_program && !is_read,
            width: width.filter(|_| is_terminal),
            key: None,
        }
    }

    /// Keeps this key out of everything that is written from now on.
    pub(crate) fn hide(&mut self, key: &str) {
        self.key = Some(key.to_owned());
    }

    /// Whether a person is there to answer a question.
    pub(crate) fn can_ask() -> bool {
        io::stdin().is_terminal() && io::stderr().is_terminal()
    }

    /// Writes a result.
    pub(crate) fn show(&self, report: &Report) -> Outcome {
        let text = match self.format {
            Format::Table => self.words(&report.blocks),
            Format::Json => pretty(&report.data),
            Format::Lines => match &report.entries {
                Some(entries) => lines(entries),
                None => format!("{}\n", report.data),
            },
            Format::Quiet => lines(&report.ids),
        };
        self.out(&text)
    }

    /// Writes entries of a long list as they come, for `--jsonl`.
    pub(crate) fn stream(&self, entries: &[Value]) -> Outcome {
        self.out(&lines(entries))
    }

    /// Writes a text as it is.
    pub(crate) fn out(&self, text: &str) -> Outcome {
        let text = match &self.key {
            Some(key) => text.replace(key.as_str(), "[hidden]"),
            None => text.to_owned(),
        };
        let mut output = anstream::stdout().lock();
        let written = output
            .write_all(text.as_bytes())
            .and_then(|()| output.flush());
        match written {
            // Whoever read the output has seen enough.
            Err(error) if error.kind() == ErrorKind::BrokenPipe => std::process::exit(0),
            Err(error) => Err(Failure::local(format!(
                "The result could not be written: {error}"
            ))),
            Ok(()) => Ok(()),
        }
    }

    /// Says something a person needs to read before they go on.
    pub(crate) fn say(&self, text: &str) {
        self.err(&format!("{}\n", harmless(text)));
    }

    /// Writes over the current line of the terminal, for work that goes on. Elsewhere nothing is written.
    pub(crate) fn progress(&self, text: &str) {
        if self.format != Format::Quiet && io::stderr().is_terminal() {
            self.err(&format!("\r\u{1b}[2K{DIM}{}{PLAIN}", one_line(text)));
        }
    }

    /// Takes the line of [`Self::progress`] away.
    pub(crate) fn progress_ends(&self) {
        if self.format != Format::Quiet && io::stderr().is_terminal() {
            self.err("\r\u{1b}[2K");
        }
    }

    /// Writes a failure, with what to do next.
    pub(crate) fn failure(&self, failure: &Failure) {
        if self.failures_as_json {
            self.err(&pretty(&failure.document()));
            return;
        }
        let message = harmless(&failure.message);
        self.err(&format!("{RED}{BOLD}error:{PLAIN} {message}\n"));
        for advice in &failure.next {
            self.err(&format!("  {}\n", harmless(advice)));
        }
    }

    fn err(&self, text: &str) {
        let text = hidden(text, self.key.as_deref());
        // When nobody can read it, there is nobody to tell.
        let _ = anstream::stderr().lock().write_all(text.as_bytes());
    }

    fn words(&self, blocks: &[Block]) -> String {
        let mut lines = Vec::new();
        for block in blocks {
            self.add(&mut lines, block);
        }
        lines.into_iter().map(|line| line + "\n").collect()
    }

    fn add(&self, lines: &mut Vec<String>, block: &Block) {
        match block {
            Block::Heading(heading) => {
                if !lines.is_empty() {
                    lines.push(String::new());
                }
                lines.push(format!("{BOLD}{}{PLAIN}", one_line(heading)));
            }
            Block::Line(line) => lines.push(one_line(line)),
            Block::Facts(facts) => {
                let longest = facts.iter().map(|(name, _)| name.len()).max();
                let width = longest.unwrap_or_default() + 2;
                let facts = facts.iter();
                lines.extend(facts.map(|(name, value)| {
                    let value = one_line(value);
                    format!("{DIM}{name:width$}{PLAIN}{value}")
                }));
            }
            Block::Table(table) => {
                let mut rows = table.lines(self.width).into_iter();
                let headings = rows.next();
                lines.extend(headings.map(|line| format!("{DIM}{line}{PLAIN}")));
                lines.extend(rows);
            }
            Block::Text(long) => lines.push(harmless(long).trim_end().to_owned()),
            Block::Gap => lines.push(String::new()),
        }
    }
}

/// One line for each.
fn lines(entries: &[impl Display]) -> String {
    let lines: Vec<String> = entries.iter().map(|entry| format!("{entry}\n")).collect();
    lines.concat()
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen {
            format: Format::Table,
            failures_as_json: false,
            width: None,
            key: None,
        }
    }

    #[test]
    fn blocks_become_words() {
        let mut table = Table::new(&["Name"]);
        table.row(["Acme".to_owned()]);
        let blocks = [
            Block::Heading("Projects".to_owned()),
            Block::Facts(vec![("Server".to_owned(), "example.com".to_owned())]),
            Block::Table(table),
            Block::Heading("Next".to_owned()),
        ];
        let plain = anstream::adapter::strip_str(&screen().words(&blocks)).to_string();
        assert_eq!(plain, "Projects\nServer  example.com\nNAME\nAcme\n\nNext\n");
    }

    #[test]
    fn a_list_knows_its_ids() {
        let entries = vec![
            serde_json::json!({ "id": "one" }),
            serde_json::json!({ "name": "no id" }),
        ];
        let report = Report::list(entries.clone());
        assert_eq!(report.ids, ["one"]);
        assert_eq!(report.data, Value::Array(entries));
    }
}
