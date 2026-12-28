// SPDX-License-Identifier: Apache-2.0
//! Makes the text of an article safe to stand in an MDX file.
//!
//! MDX reads braces as expressions and `<` as a component. Outside code they become plain text here; inside code they
//! mean nothing special already. It also reads a line that starts with `import` or `export` as a module, wherever a
//! block can start. Such a line becomes text too.

use super::body::Body;
use crate::markdown::with_block_starts;
use crate::work::{TooLongError, Work};

const FENCE_MIN_LENGTH: usize = 3;
const FENCE_MAX_INDENT: usize = 3;

/// The marks around a block of code: which character, and how many.
#[derive(Clone, Copy)]
struct Fence {
    mark: char,
    length: usize,
}

/// Escapes what MDX would read as code, outside the code of the article.
///
/// # Errors
///
/// [`TooLongError`] when a paragraph, a table or the whole text holds so much that the server would work on it for long.
pub fn mdx_safe(markdown: &str) -> Result<String, TooLongError> {
    let work = Work::new();
    let safe = safe_body(Body::new(markdown), &work);
    work.checked(safe, markdown)
}

/// The body of an MDX file.
///
/// No text of an article may reach MDX as code. The escaping line by line misses code that opens behind the marker of a
/// list, code between backticks over several lines, a mark that has its backslash already, and one right behind an
/// address. A body in which it left a mark bare is escaped again from the start, the way MDX reads it. Every other file
/// keeps the bytes it always had.
pub(super) fn safe_body(body: Body, work: &Work) -> String {
    let written = body.changed(escaped);
    let written = if written.leaves_code(work) {
        body.escaped(work)
    } else {
        written
    };
    modules_as_text(written.into_text(), work)
}

/// The text with its braces and `<` escaped line by line, the way Pinler always did it.
fn escaped(markdown: &str) -> String {
    let mut open: Option<Fence> = None;
    let lines = markdown.split('\n').map(|line| {
        if let Some(fence) = open {
            if closes(line, fence) {
                open = None;
            }
            return line.to_owned();
        }
        open = opened(line);
        if open.is_some() {
            return line.to_owned();
        }
        escaped_line(line)
    });
    lines.collect::<Vec<String>>().join("\n")
}

/// Turns the lines MDX would read as a module into text. It needs the whole body of a file, because MDX can take code
/// that opens before the mini-tool to go on behind it.
fn modules_as_text(body: String, work: &Work) -> String {
    if body.split(['\r', '\n']).any(is_module) {
        return with_block_starts(&body, module_as_text, work);
    }
    body
}

fn is_module(line: &str) -> bool {
    line.starts_with("import ") || line.starts_with("export ")
}

/// The first letter as a reference reads back as the same word. A blank before the word would not last: a site that
/// trims the text behind the front matter takes it away.
fn module_as_text(line: &str) -> Option<String> {
    let first = line.chars().next().filter(|_| is_module(line))?;
    Some(format!("&#{};{}", u32::from(first), &line[1..]))
}

/// The run of backticks or tildes a line starts with, and what follows it.
fn run_at_start(line: &str) -> Option<(Fence, &str)> {
    let content = line.trim_start_matches(' ');
    if line.len() - content.len() > FENCE_MAX_INDENT {
        return None;
    }
    let mark = content.chars().next().filter(|one| "`~".contains(*one))?;
    let rest = content.trim_start_matches(mark);
    let length = content.len() - rest.len();
    (length >= FENCE_MIN_LENGTH).then_some((Fence { mark, length }, rest))
}

/// A block of code opens. A line whose end is `\r\n` never counts, so files keep the escapes they were written with.
fn opened(line: &str) -> Option<Fence> {
    if line.contains(['\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    let (fence, info) = run_at_start(line)?;
    let backtick_in_info = fence.mark == '`' && info.contains('`');
    (!backtick_in_info).then_some(fence)
}

/// It closes on a line of the same mark, at least as long, with nothing after it.
fn closes(line: &str, open: Fence) -> bool {
    run_at_start(line).is_some_and(|(fence, rest)| {
        let empty = rest.trim_matches([' ', '\t']).is_empty();
        empty && fence.mark == open.mark && fence.length >= open.length
    })
}

/// Code inside the line is read as Markdown reads it, so text between runs of backticks of different lengths is text.
fn escaped_line(line: &str) -> String {
    let mut escaped = String::with_capacity(line.len());
    let mut text_start = 0;
    let mut at = 0;
    while let Some((start, length)) = next_run(line, at) {
        at = start + length;
        let Some(close) = closing_run(line, at, length) else {
            continue;
        };
        at = close + length;
        push_escaped(&mut escaped, &line[text_start..start]);
        escaped.push_str(&line[start..at]);
        text_start = at;
    }
    push_escaped(&mut escaped, &line[text_start..]);
    escaped
}

/// Where the next run of backticks starts, and its length.
fn next_run(line: &str, from: usize) -> Option<(usize, usize)> {
    let start = from + line[from..].find('`')?;
    let run = line[start..].bytes().take_while(|byte| *byte == b'`');
    Some((start, run.count()))
}

/// The next run of exactly this length.
fn closing_run(line: &str, from: usize, length: usize) -> Option<usize> {
    let mut at = from;
    while let Some((start, found)) = next_run(line, at) {
        if found == length {
            return Some(start);
        }
        at = start + found;
    }
    None
}

fn push_escaped(escaped: &mut String, text: &str) {
    for character in text.chars() {
        if matches!(character, '{' | '}' | '<') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
}
