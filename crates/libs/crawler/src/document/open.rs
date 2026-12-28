// SPDX-License-Identifier: Apache-2.0
//! The tags that are open where the reader stands, and what follows from them.

use ever_pinler_audit_rule_api::Place;
use html5gum::StartTag;

/// Pages nest less deep than this. Tags that go deeper are read as if they stood beside each other.
const DEEPEST: usize = 512;

/// Where a text counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Bucket {
    /// In the part the page calls its main one.
    Main,
    /// In no part with a name.
    Rest,
    /// In a menu, the top, the end, or beside the main part.
    Menus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one fact about the tags that are open"
)]
struct Standing {
    place: Place,
    is_main: bool,
    /// Inside a part of its own, whose top and end are not those of the page.
    is_sectioned: bool,
    is_hidden: bool,
    is_drawing: bool,
    is_template: bool,
    is_code: bool,
}

const OUTSIDE: Standing = Standing {
    place: Place::Body,
    is_main: false,
    is_sectioned: false,
    is_hidden: false,
    is_drawing: false,
    is_template: false,
    is_code: false,
};

/// The open tags, the outermost first.
#[derive(Debug, Default)]
pub(super) struct OpenTags(Vec<(String, Standing)>);

impl OpenTags {
    fn now(&self) -> Standing {
        self.0.last().map_or(OUTSIDE, |(_, standing)| *standing)
    }

    pub(super) fn start(&mut self, name: &str, tag: &StartTag<()>) {
        let stays_open = !is_void(name) && !is_closed_by_others(name);
        if stays_open && self.0.len() < DEEPEST {
            let standing = self.now().inside(name, tag);
            self.0.push((name.to_owned(), standing));
        }
    }

    /// Closes the last tag of this name with everything in it. A tag for a piece of text closes nothing beyond the
    /// block it stands in, as a browser reads it.
    pub(super) fn end(&mut self, name: &str) {
        let stops_at_block = !is_block(name);
        for index in (0..self.0.len()).rev() {
            let open = self.0[index].0.as_str();
            if open == name {
                self.0.truncate(index);
                return;
            }
            if stops_at_block && is_block(open) {
                return;
            }
        }
    }

    pub(super) fn place(&self) -> Place {
        self.now().place
    }

    pub(super) fn bucket(&self) -> Bucket {
        let now = self.now();
        match now.place {
            Place::Header | Place::Navigation | Place::Aside | Place::Footer => Bucket::Menus,
            Place::Main | Place::Body if now.is_main => Bucket::Main,
            Place::Main | Place::Body => Bucket::Rest,
        }
    }

    pub(super) fn is_hidden(&self) -> bool {
        self.now().is_hidden
    }

    pub(super) fn is_drawing(&self) -> bool {
        self.now().is_drawing
    }

    pub(super) fn is_template(&self) -> bool {
        self.now().is_template
    }

    /// Whether a text here is a script or a style.
    pub(super) fn is_code(&self) -> bool {
        self.now().is_code
    }
}

impl Standing {
    fn inside(self, name: &str, tag: &StartTag<()>) -> Self {
        let place = self.place_of(name, tag);
        let is_code = matches!(name, "script" | "style" | "noscript");
        let never_shown = matches!(
            name,
            "template"
                | "svg"
                | "math"
                | "select"
                | "textarea"
                | "iframe"
                | "object"
                | "video"
                | "audio"
                | "canvas"
        );
        let is_closed = name == "dialog" && !tag.attributes.contains_key(b"open".as_slice());
        let starts_main = place == Some(Place::Main) && name != "article";
        let starts_section = matches!(name, "main" | "article" | "section" | "nav" | "aside");
        Self {
            place: place.unwrap_or(self.place),
            is_main: self.is_main || starts_main,
            is_sectioned: self.is_sectioned || starts_section,
            is_hidden: self.is_hidden || is_code || never_shown || is_closed || hides(tag),
            is_drawing: self.is_drawing || name == "svg",
            is_template: self.is_template || name == "template",
            is_code,
        }
    }

    /// The part a tag begins. The top and the end of an article are not those of the page.
    fn place_of(self, name: &str, tag: &StartTag<()>) -> Option<Place> {
        let role = tag.attributes.get(b"role".as_slice());
        let role = role.map(|role| role.to_ascii_lowercase());
        let by_role = match role.as_deref() {
            Some(b"banner") => Some(Place::Header),
            Some(b"navigation" | b"menu" | b"menubar") => Some(Place::Navigation),
            Some(b"main") => Some(Place::Main),
            Some(b"complementary") => Some(Place::Aside),
            Some(b"contentinfo") => Some(Place::Footer),
            _ => None,
        };
        let by_name = match name {
            "nav" => Some(Place::Navigation),
            "main" => Some(Place::Main),
            "aside" => Some(Place::Aside),
            "article" if self.place == Place::Body => Some(Place::Main),
            "header" if !self.is_sectioned => Some(Place::Header),
            "footer" if !self.is_sectioned => Some(Place::Footer),
            _ => None,
        };
        by_role.or(by_name)
    }
}

fn hides(tag: &StartTag<()>) -> bool {
    let style = tag.attributes.get(b"style".as_slice());
    let is_invisible = style.is_some_and(|style| {
        let style: Vec<u8> = style
            .iter()
            .filter(|byte| !byte.is_ascii_whitespace())
            .map(u8::to_ascii_lowercase)
            .collect();
        contains(&style, b"display:none") || contains(&style, b"visibility:hidden")
    });
    is_invisible || tag.attributes.contains_key(b"hidden".as_slice())
}

fn contains(text: &[u8], part: &[u8]) -> bool {
    text.windows(part.len()).any(|window| window == part)
}

/// A tag that never has an end.
fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// A tag whose end may be left out, and the frame of the page. They say nothing about the place.
fn is_closed_by_others(name: &str) -> bool {
    matches!(
        name,
        "html"
            | "head"
            | "body"
            | "p"
            | "li"
            | "dt"
            | "dd"
            | "option"
            | "optgroup"
            | "tr"
            | "td"
            | "th"
            | "thead"
            | "tbody"
            | "tfoot"
            | "colgroup"
            | "caption"
            | "rp"
            | "rt"
    )
}

/// A tag that begins a line of its own. Every tag counts as one that is not known to stand inside a line.
pub(super) fn is_block(name: &str) -> bool {
    !matches!(
        name,
        "a" | "abbr"
            | "acronym"
            | "b"
            | "bdi"
            | "bdo"
            | "big"
            | "cite"
            | "code"
            | "data"
            | "del"
            | "dfn"
            | "em"
            | "font"
            | "i"
            | "img"
            | "ins"
            | "kbd"
            | "label"
            | "mark"
            | "meta"
            | "link"
            | "noscript"
            | "q"
            | "rp"
            | "rt"
            | "ruby"
            | "s"
            | "samp"
            | "script"
            | "small"
            | "span"
            | "strike"
            | "strong"
            | "style"
            | "sub"
            | "sup"
            | "svg"
            | "time"
            | "tt"
            | "u"
            | "var"
            | "wbr"
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::places;
    use super::*;

    #[test]
    fn the_part_of_a_page_follows_from_its_tags() {
        let html = "<body><header><a href=1>1</a><nav><a href=2>2</a></nav></header>
            <a href=3>3</a><main><a href=4>4</a><aside><a href=5>5</a></aside></main>
            <footer><a href=6>6</a></footer>";
        let expected = [
            Place::Header,
            Place::Navigation,
            Place::Body,
            Place::Main,
            Place::Aside,
            Place::Footer,
        ];
        assert_eq!(places(html), expected);
    }

    #[test]
    fn the_top_of_an_article_is_not_the_top_of_the_page() {
        let html =
            "<article><header><a href=1>1</a></header><footer><a href=2>2</a></footer></article>
            <section><header><a href=3>3</a></header></section>";
        assert_eq!(places(html), [Place::Main, Place::Main, Place::Body]);
    }

    #[test]
    fn a_role_says_the_same_as_a_tag() {
        let html =
            "<div role=navigation><div><a href=1>1</a></div><a href=2>2</a></div><a href=3>3</a>
            <div role=main><a href=4>4</a></div>";
        let expected = [
            Place::Navigation,
            Place::Navigation,
            Place::Body,
            Place::Main,
        ];
        assert_eq!(places(html), expected);
    }

    #[test]
    fn a_tag_that_was_never_closed_ends_with_its_block() {
        let html =
            "<nav><ul><li><a href=1>1</a><li><span><a href=2>2</a></ul></nav></span><a href=3>3</a>
            <main><div><span></div><a href=4>4</a></span></main><a href=5>5</a>";
        let expected = [
            Place::Navigation,
            Place::Navigation,
            Place::Body,
            Place::Main,
            Place::Body,
        ];
        assert_eq!(places(html), expected);
    }

    #[test]
    fn a_page_that_nests_without_end_is_read_to_its_end() {
        let html = format!(
            "{}<a href=1>1</a>{}",
            "<div>".repeat(50_000),
            "</div>".repeat(50_000)
        );
        assert_eq!(places(&html), [Place::Body]);
    }
}
