// SPDX-License-Identifier: Apache-2.0
//! HTML as text.

use html5gum::{DefaultEmitter, StartTag, Token, Tokenizer};

/// More of a mail is not read, in bytes.
const LARGEST: usize = 1024 * 1024;
const LONGEST_ADDRESS: usize = 2000;
/// Marks in front of a line. A mail that was answered more often gets no more of them.
const DEEPEST: usize = 10;

const LEFT_OUT: [&str; 4] = ["script", "style", "title", "template"];
/// They stand on lines of their own.
const BLOCKS: [&str; 22] = [
    "address", "article", "aside", "body", "center", "dd", "div", "dl", "dt", "fieldset", "figure",
    "footer", "form", "header", "legend", "li", "main", "nav", "option", "section", "table", "tr",
];
/// They have an empty line around them.
const PARAGRAPHS: [&str; 12] = [
    "blockquote",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "ol",
    "p",
    "pre",
    "ul",
];

/// The text of a mail in HTML. Nothing is loaded, and nothing is left out because a style hides it. A link shows where it
/// leads when its label says something else. Lines of a quoted mail begin with `>`.
pub fn html_to_text(html: &str) -> String {
    let (html, _) = html.split_at(html.floor_char_boundary(LARGEST));
    let mut text = Text::default();
    let mut left_out: Option<Vec<u8>> = None;
    let mut emitter = DefaultEmitter::default();
    emitter.naively_switch_states(true);
    for token in Tokenizer::new_with_emitter(html, emitter) {
        let Ok(token) = token;
        match (&left_out, token) {
            (None, Token::StartTag(tag)) => {
                let name = String::from_utf8_lossy(&tag.name).into_owned();
                if LEFT_OUT.contains(&name.as_str()) {
                    left_out = (!tag.self_closing).then(|| tag.name.to_vec());
                } else {
                    text.open(&name, &tag);
                }
            }
            (None, Token::EndTag(tag)) => text.close(&String::from_utf8_lossy(&tag.name)),
            (None, Token::String(words)) => text.write(&String::from_utf8_lossy(&words)),
            (Some(name), Token::EndTag(tag)) if *name == *tag.name => left_out = None,
            _ => {}
        }
    }
    text.finish()
}

#[derive(Default)]
struct Text {
    lines: Vec<String>,
    line: String,
    /// Whether the line has more than spaces. Looking for it each time would take as long as the line is, for every tag.
    has_words: bool,
    quoted: usize,
    /// Inside text whose line breaks count.
    laid_out: usize,
    link: Option<Link>,
    /// A point of a list begins, and nothing stands in it yet.
    is_point: bool,
}

struct Link {
    address: String,
    label: String,
}

impl Text {
    fn open(&mut self, name: &str, tag: &StartTag<()>) {
        let attribute = |name: &str| {
            let value = tag.attributes.get(name.as_bytes())?;
            Some(String::from_utf8_lossy(value).trim().to_owned())
        };
        self.break_at(name);
        match name {
            "br" => self.end_line(),
            "blockquote" => self.quoted += 1,
            "pre" => self.laid_out += 1,
            "li" => self.is_point = true,
            "td" | "th" => self.write(" "),
            "img" => self.write(&attribute("alt").unwrap_or_default()),
            "a" => {
                self.end_link();
                let address = attribute("href").filter(|address| is_shown(address));
                self.link = address.map(|address| Link {
                    address,
                    label: String::new(),
                });
            }
            _ => {}
        }
    }

    fn close(&mut self, name: &str) {
        if name == "a" {
            self.end_link();
        }
        self.break_at(name);
        match name {
            "blockquote" => self.quoted = self.quoted.saturating_sub(1),
            "pre" => self.laid_out = self.laid_out.saturating_sub(1),
            _ => {}
        }
    }

    fn write(&mut self, words: &str) {
        if let Some(link) = &mut self.link {
            link.label.push_str(words);
        }
        for sign in words.chars() {
            let is_space = sign.is_whitespace();
            if self.laid_out > 0 && sign == '\n' {
                self.end_line();
            } else if !is_space {
                if std::mem::take(&mut self.is_point) {
                    self.line.push_str("- ");
                }
                self.line.push(sign);
                self.has_words = true;
            } else if self.laid_out > 0 || !self.line.ends_with(' ') {
                self.line.push(' ');
            }
        }
    }

    fn end_link(&mut self) {
        let Some(link) = self.link.take() else {
            return;
        };
        if bare(&link.label) != bare(&link.address) {
            let shown = link.address;
            let is_apart = self.line.is_empty() || self.line.ends_with(' ');
            let space = if is_apart { "" } else { " " };
            self.line.extend([space, "(", &shown, ")"]);
            self.has_words = true;
        }
    }

    /// A block ends the line it stands behind, a paragraph leaves a line empty.
    fn break_at(&mut self, name: &str) {
        let is_paragraph = PARAGRAPHS.contains(&name);
        if (is_paragraph || BLOCKS.contains(&name)) && self.has_words {
            self.end_line();
        }
        if is_paragraph {
            self.line.clear();
            self.end_line();
        }
    }

    fn end_line(&mut self) {
        self.has_words = false;
        let line = std::mem::take(&mut self.line);
        let line = if self.laid_out > 0 {
            line.trim_end()
        } else {
            line.trim()
        };
        let marks = "> ".repeat(self.quoted.min(DEEPEST));
        let line = format!("{marks}{line}").trim_end().to_owned();
        // Paragraphs inside each other leave one line empty between them.
        let follows_blank = self.lines.last().is_none_or(|last| is_blank(last));
        if !(is_blank(&line) && follows_blank) {
            self.lines.push(line);
        }
    }

    fn finish(mut self) -> String {
        self.end_link();
        self.end_line();
        while self.lines.last().is_some_and(|last| is_blank(last)) {
            self.lines.pop();
        }
        self.lines.join("\n")
    }
}

/// Whether a line has nothing but the marks of a quoted mail.
fn is_blank(line: &str) -> bool {
    line.trim_matches(['>', ' ']).is_empty()
}

/// Addresses that a person can use. A script is none.
fn is_shown(address: &str) -> bool {
    let start = address
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    address.len() <= LONGEST_ADDRESS
        && matches!(start.as_str(), "http" | "https" | "mailto" | "tel")
}

/// What a label and an address have in common when they say the same.
fn bare(address: &str) -> String {
    let address = address.trim().to_lowercase();
    let starts = ["https://", "http://", "mailto:", "tel:"];
    let address = starts.iter().fold(address.as_str(), |address, start| {
        address.strip_prefix(start).unwrap_or(address)
    });
    address.trim_end_matches('/').to_owned()
}
