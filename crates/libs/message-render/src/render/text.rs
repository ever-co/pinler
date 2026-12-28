// SPDX-License-Identifier: Apache-2.0
//! The same message in plain text, for programs and people who want no page.

use ever_pinler_templates_api::{GoesTo, Part};

use super::{Links, Parts, ends_with_a_line};
use crate::fill::behind_a_wall;
use crate::filled::{Filled, FilledBlock, FilledLine, FilledPiece};

const ACROSS: &str = "---";

/// The text, with one empty line between two blocks.
pub(crate) fn plain_text(filled: &Filled, footer: &[FilledLine], links: &mut Links) -> Vec<Part> {
    let mut page = Page {
        links,
        parts: Parts::default(),
        is_first: true,
    };
    page.blocks(&filled.blocks);
    if !footer.is_empty() {
        if !ends_with_a_line(&filled.blocks) {
            page.begin_block();
            page.parts.put(ACROSS);
        }
        for line in footer {
            page.parts.put("\n");
            page.line(line, "");
        }
    }
    page.parts.put("\n");
    page.parts.all()
}

struct Page<'a> {
    links: &'a mut Links,
    parts: Parts,
    is_first: bool,
}

/// Words that lead to one page, or to none.
struct Stretch<'a> {
    link: Option<&'a GoesTo>,
    words: String,
}

impl Page<'_> {
    fn begin_block(&mut self) {
        if !std::mem::take(&mut self.is_first) {
            self.parts.put("\n\n");
        }
    }

    fn blocks(&mut self, blocks: &[FilledBlock]) {
        for block in blocks {
            match block {
                FilledBlock::Heading { line, .. } | FilledBlock::Text(line) => {
                    self.begin_block();
                    self.line(line, "");
                }
                FilledBlock::Quote(line) => {
                    self.begin_block();
                    self.parts.put("> ");
                    self.line(line, "> ");
                }
                FilledBlock::List { numbered, items } => {
                    self.begin_block();
                    self.list(*numbered, items);
                }
                FilledBlock::Button { line, to } => {
                    self.begin_block();
                    let label = stretches(line).into_iter().map(|one| one.words);
                    let label: String = label.collect();
                    self.parts.put(&[label.trim(), ": "].concat());
                    self.address(to);
                }
                FilledBlock::Picture { words, to, .. } => self.picture(words, to.as_ref()),
                FilledBlock::Line => {
                    self.begin_block();
                    self.parts.put(ACROSS);
                }
                FilledBlock::Space(_) => {}
                FilledBlock::Columns(columns) => {
                    for column in columns {
                        self.blocks(column);
                    }
                }
            }
        }
    }

    fn list(&mut self, is_numbered: bool, items: &[FilledLine]) {
        for (number, item) in (1_usize..).zip(items) {
            if number > 1 {
                self.parts.put("\n");
            }
            let sign = if is_numbered {
                format!("{number}. ")
            } else {
                "- ".to_owned()
            };
            self.parts.put(&sign);
            self.line(item, &" ".repeat(sign.len()));
        }
    }

    /// A picture is what it shows, in words. One that only decorates is left out.
    fn picture(&mut self, words: &str, to: Option<&GoesTo>) {
        let words = in_one_line(words);
        let words = words.trim();
        match (words.is_empty(), to) {
            (true, None) => {}
            (true, Some(to)) => {
                self.begin_block();
                self.address(to);
            }
            (false, to) => {
                self.begin_block();
                self.parts.put(words);
                if let Some(to) = to {
                    self.parts.put(": ");
                    self.address(to);
                }
            }
        }
    }

    /// A line, with `begins` in front of each new line inside it. The address of a link stands behind its words.
    fn line(&mut self, line: &FilledLine, begins: &str) {
        for Stretch { link, words } in stretches(line) {
            let words = words.replace('\n', &["\n", begins].concat());
            let Some(to) = link else {
                self.parts.put(&words);
                continue;
            };
            let said = words.trim_end();
            if says_the_address(said, to) {
                self.address(to);
            } else {
                self.parts.put(&[said, " ("].concat());
                self.address(to);
                self.parts.put(")");
            }
            self.parts.put(&words[said.len()..]);
        }
    }

    /// The address of a page has its number, a mail address stands there at once.
    fn address(&mut self, to: &GoesTo) {
        if let Some(mailbox) = mailbox(to) {
            self.parts.put(mailbox);
        } else {
            self.parts.link(self.links.number(to));
        }
    }
}

fn stretches(line: &FilledLine) -> Vec<Stretch<'_>> {
    let mut found: Vec<Stretch<'_>> = Vec::new();
    for piece in line {
        match piece {
            FilledPiece::Break => match found.last_mut() {
                Some(last) => last.words.push('\n'),
                None => found.push(Stretch {
                    link: None,
                    words: "\n".to_owned(),
                }),
            },
            FilledPiece::Words {
                text,
                link,
                is_apart,
                ..
            } => {
                let words = in_one_line(&behind_a_wall(text, *is_apart));
                match found.last_mut() {
                    Some(last) if last.link == link.as_ref() => last.words.push_str(&words),
                    _ => found.push(Stretch {
                        link: link.as_ref(),
                        words,
                    }),
                }
            }
        }
    }
    found
}

/// A new line inside a value is no new line of the text.
fn in_one_line(words: &str) -> String {
    words.replace('\n', " ")
}

/// The mail address that a link writes to.
fn mailbox(to: &GoesTo) -> Option<&str> {
    let GoesTo::Page { address, .. } = to else {
        return None;
    };
    let mailbox = address.strip_prefix("mailto:")?;
    Some(
        mailbox
            .split_once('?')
            .map_or(mailbox, |(before, _)| before),
    )
}

/// Whether the words of a link are its address already, with or without `https://`.
fn says_the_address(words: &str, to: &GoesTo) -> bool {
    let GoesTo::Page { address, .. } = to else {
        return false;
    };
    let bare = |text: &str| {
        let text = text.strip_prefix("https://").unwrap_or(text);
        text.strip_suffix('/').unwrap_or(text).to_owned()
    };
    mailbox(to) == Some(words) || bare(address) == bare(words)
}
