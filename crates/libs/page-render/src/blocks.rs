// SPDX-License-Identifier: Apache-2.0
//! Draws the blocks of a text. Nobody knows who reads a page, so what depends on a person stands there as for somebody
//! nothing is known about.

use ever_pinler_templates_api::{
    Block, Blocks, Condition, Content, HeadingSize, LinkTo, Piece, WhenEmpty, Words,
};

use crate::html::Html;
use crate::link;
use crate::page::Pictures;

/// Draws the texts of one page, one after the other, so that its headings follow each other.
pub(crate) struct Drawing<'a> {
    pictures: &'a Pictures,
    has_title: bool,
    has_heading: bool,
}

impl<'a> Drawing<'a> {
    pub(crate) const fn new(pictures: &'a Pictures) -> Self {
        Self {
            pictures,
            has_title: false,
            has_heading: false,
        }
    }

    /// Writes the title of the page itself, when none of its texts has one.
    pub(crate) fn title(&mut self, html: &mut Html, title: &str) {
        html.raw("<h1>");
        html.text(title);
        html.raw("</h1>");
        self.has_title = true;
    }

    /// A heading of the page itself.
    pub(crate) fn heading(&mut self, html: &mut Html, words: &str) {
        html.raw("<h2>");
        html.text(words);
        html.raw("</h2>");
        self.has_heading = true;
    }

    pub(crate) fn blocks(&mut self, html: &mut Html, blocks: &[Block]) {
        for block in blocks {
            if block.when.as_ref().is_none_or(shows) {
                self.content(html, &block.content);
            }
        }
    }

    fn content(&mut self, html: &mut Html, content: &Content) {
        match content {
            Content::Heading { size, line } => self.heading_of(html, *size, line),
            Content::Text { line } => paragraph(html, line),
            Content::List { numbered, items } => list(html, *numbered, items),
            Content::Quote { line } => {
                html.raw("<blockquote>");
                paragraph(html, line);
                html.raw("</blockquote>");
            }
            Content::Button { line, to } => button(html, line, to),
            Content::Picture { picture, words, to } => {
                self.picture(html, *picture, words, to.as_ref());
            }
            Content::Line => html.raw("<hr>"),
            Content::Space { height } => {
                let class = format!("space-{height}");
                html.tag("div").with("class", &class).end();
                html.raw("</div>");
            }
            Content::Columns { columns } => {
                html.raw("<div class=\"columns\">");
                for column in columns {
                    html.raw("<div>");
                    self.blocks(html, column);
                    html.raw("</div>");
                }
                html.raw("</div>");
            }
            Content::Personal(personal) => paragraph(html, &personal.otherwise),
        }
    }

    /// The first large heading is the title of the page. No level is left out on the way down.
    fn heading_of(&mut self, html: &mut Html, size: HeadingSize, line: &[Piece]) {
        let (begin, end) = match size {
            HeadingSize::Large if !self.has_title => {
                self.has_title = true;
                ("<h1>", "</h1>")
            }
            HeadingSize::Large => {
                self.has_heading = true;
                ("<h2>", "</h2>")
            }
            HeadingSize::Small if self.has_heading => ("<h3>", "</h3>"),
            HeadingSize::Small => ("<h2>", "</h2>"),
        };
        html.raw(begin);
        pieces(html, line, true);
        html.raw(end);
    }

    fn picture(
        &self,
        html: &mut Html,
        picture: ever_pinler_templates_api::PictureId,
        words: &str,
        to: Option<&LinkTo>,
    ) {
        let Some(picture) = self.pictures.get(&picture) else {
            return;
        };
        let address = to.and_then(link::address);
        html.raw("<p>");
        if let Some(address) = address {
            begin_link(html, address, None);
        }
        picture.draw(html, words, false);
        if address.is_some() {
            html.raw("</a>");
        }
        html.raw("</p>");
    }
}

/// Whether a text has a large heading that shows, which is the title of its page then.
pub(crate) fn has_title(text: &Blocks) -> bool {
    let is_title = |block: &Block| {
        let is_large = matches!(
            block.content,
            Content::Heading {
                size: HeadingSize::Large,
                ..
            }
        );
        is_large && block.when.as_ref().is_none_or(shows)
    };
    text.blocks.iter().any(is_title)
}

/// Whether a condition holds for somebody nothing is known about.
const fn shows(condition: &Condition) -> bool {
    matches!(condition, Condition::NotKnown(_))
}

fn paragraph(html: &mut Html, line: &[Piece]) {
    html.raw("<p>");
    pieces(html, line, true);
    html.raw("</p>");
}

fn list(html: &mut Html, numbered: bool, items: &[Vec<Piece>]) {
    html.raw(if numbered { "<ol>" } else { "<ul>" });
    for item in items {
        html.raw("<li>");
        pieces(html, item, true);
        html.raw("</li>");
    }
    html.raw(if numbered { "</ol>" } else { "</ul>" });
}

/// A button that leads nowhere is no button, so only one with a good address is there.
fn button(html: &mut Html, line: &[Piece], to: &LinkTo) {
    let Some(address) = link::address(to) else {
        return;
    };
    html.raw("<p>");
    begin_link(html, address, Some("button"));
    pieces(html, line, false);
    html.raw("</a></p>");
}

pub(crate) fn begin_link(html: &mut Html, address: &str, class: Option<&str>) {
    let leaves = address.starts_with("https://");
    let tag = html.tag("a").maybe("class", class).with("href", address);
    tag.maybe("rel", leaves.then_some("noopener")).end();
}

fn pieces(html: &mut Html, line: &[Piece], with_links: bool) {
    for piece in line {
        match piece {
            Piece::Words(Words { text, style }) => {
                let to = style.link.as_ref().filter(|_| with_links);
                let to = to.and_then(link::address);
                if let Some(address) = to {
                    begin_link(html, address, None);
                }
                html.raw(if style.bold { "<strong>" } else { "" });
                html.raw(if style.italic { "<em>" } else { "" });
                html.text(text);
                html.raw(if style.italic { "</em>" } else { "" });
                html.raw(if style.bold { "</strong>" } else { "" });
                html.raw(if to.is_some() { "</a>" } else { "" });
            }
            Piece::Field(field) => {
                if let Some(WhenEmpty::Say(text)) = &field.when_empty {
                    html.text(text);
                }
            }
            Piece::Break => html.raw("<br>"),
            Piece::When {
                condition,
                then,
                otherwise,
            } => {
                let shown = if shows(condition) { then } else { otherwise };
                pieces(html, shown, with_links);
            }
        }
    }
}
