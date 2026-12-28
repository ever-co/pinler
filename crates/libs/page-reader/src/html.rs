// SPDX-License-Identifier: Apache-2.0
//! A page as the tree a browser makes of it, whatever its mistakes.

use std::collections::HashSet;
use std::time::Duration;

use ever_pinler_crawler::Clock;
use ever_pinler_text_rules::characters::{is_space, trim};
use html5ever::driver::{ParseOpts, parse_document};
use html5ever::tendril::{StrTendril, TendrilSink as _};
use scraper::node::Element;
use scraper::{Html, Node};
use tokio::task::spawn_blocking;
use url::Url;

pub use scraper::ElementRef;

use crate::address::{LONGEST, led_to, without_fragment};
use crate::clock::Waits;
use crate::measured::Measured;
use crate::text::one_line;

/// How long the reading of one page into its tree may take. Every page a person wrote needs a moment only, but the time
/// grows with the depth of a page, and somebody can write one that takes minutes.
const LONGEST_READ: Duration = Duration::from_secs(5);
/// The clock and the size of the tree are looked at after so many bytes.
const PIECE: usize = 512;
/// The namespace of the elements of a page itself, not those of a drawing or a formula inside it.
const HTML: &str = "http://www.w3.org/1999/xhtml";

/// The tree of a page. It stays on the thread that read it, so its reader takes what it needs before it waits.
pub struct Tree(Html);

impl Tree {
    /// Reads a page. None: it takes too long, or its tree grows too large.
    #[must_use]
    pub fn read(page: &str, clock: &dyn Clock) -> Option<Self> {
        let ends_at = clock.now() + LONGEST_READ;
        let mut parser = parse_document(Measured::new(), ParseOpts::default());
        let mut rest = page;
        while !rest.is_empty() {
            let (piece, after) = rest.split_at(rest.floor_char_boundary(PIECE));
            parser.process(StrTendril::from(piece));
            rest = after;
            if clock.now() >= ends_at || parser.tokenizer.sink.sink.is_full() {
                return None;
            }
        }
        Some(Self(parser.finish()))
    }

    /// Reads a page on a thread for calculations and answers with what `take` makes of its tree there, so a page that
    /// takes seconds keeps nobody else waiting. None: the page cannot be read into a tree.
    pub async fn read_for<T: Send + 'static>(
        page: String,
        take: impl FnOnce(&Self) -> T + Send + 'static,
    ) -> Option<T> {
        let clock = Waits::from_now();
        let work = move || Self::read(&page, &clock).map(|tree| take(&tree));
        spawn_blocking(work).await.ok().flatten()
    }

    /// The elements with one of these names, in the order of the page.
    pub fn named<'a>(&'a self, names: &'a [&str]) -> impl Iterator<Item = ElementRef<'a>> {
        let nodes = self.0.tree.root().descendants();
        let elements = nodes.filter_map(ElementRef::wrap);
        elements.filter(|element| names.contains(&element.value().name()))
    }

    /// The elements with one of these names inside the first element of `parts`, or inside the body of a page without any
    /// of them.
    pub fn within_first<'a>(
        &'a self,
        parts: &'a [&str],
        names: &'a [&str],
    ) -> impl Iterator<Item = ElementRef<'a>> {
        let part = self.named(parts).next();
        let part = part.or_else(|| self.named(&["body"]).next());
        let nodes = part.into_iter().flat_map(|part| part.descendants().skip(1));
        let elements = nodes.filter_map(ElementRef::wrap);
        elements.filter(|element| names.contains(&element.value().name()))
    }

    /// The elements with this name inside the head.
    pub fn in_head<'a>(&'a self, name: &'a str) -> impl Iterator<Item = ElementRef<'a>> {
        let head = self.named(&["head"]).next();
        let nodes = head.into_iter().flat_map(|head| head.descendants());
        let elements = nodes.filter_map(ElementRef::wrap);
        elements.filter(move |element| element.value().name() == name)
    }

    /// The titles of the page. The title of a drawing inside it is none of them.
    pub fn titles(&self) -> impl Iterator<Item = ElementRef<'_>> {
        let titles = self.named(&["title"]);
        titles.filter(|title| &*title.value().name.ns == HTML)
    }

    /// How many elements with this name hold a text. An element inside another one with this name counts for itself, and
    /// so does the one around it.
    #[must_use]
    pub fn with_text(&self, name: &str) -> usize {
        let nodes = self.0.tree.root().descendants();
        let texts =
            nodes.filter(|node| node.value().as_text().is_some_and(|text| holds_text(text)));
        let mut seen = HashSet::new();
        let mut count = 0;
        for text in texts {
            // Everything above an element that was seen was seen with it.
            for above in text.ancestors().take_while(|above| seen.insert(above.id())) {
                let element = above.value().as_element();
                count += usize::from(element.is_some_and(|element| element.name() == name));
            }
        }
        count
    }

    /// The address the links of the page are read from. A longer one than is ever read is left out: each of its links
    /// would be too long as well.
    #[must_use]
    pub fn base(&self, page: &Url) -> Url {
        let mut bases = self.named(&["base"]).filter_map(|base| base.attr("href"));
        let declared = bases
            .next()
            .filter(|href| !href.is_empty() && href.len() <= LONGEST);
        let base = declared.and_then(|href| resolved(href, page));
        base.unwrap_or_else(|| page.clone())
    }
}

/// The address a link names, without the part after `#`. None: it names none of the web.
#[must_use]
pub fn resolved(href: &str, base: &Url) -> Option<Url> {
    led_to(href, base).ok().map(without_fragment)
}

/// All text of an element as it stands in the page, with its spaces and line ends.
#[must_use]
pub fn full_text(element: ElementRef<'_>) -> String {
    element.text().collect()
}

/// Whether an element holds a text. It reads no further than to its first sign.
#[must_use]
pub fn has_text(element: ElementRef<'_>) -> bool {
    element.text().any(holds_text)
}

fn holds_text(text: &str) -> bool {
    text.chars().any(|sign| !is_space(sign))
}

/// The text that stands in an element itself, without the text of the elements in it.
#[must_use]
pub fn own_text(element: ElementRef<'_>) -> String {
    let texts = element.children().filter_map(|node| node.value().as_text());
    texts.map(|text| &**text).collect()
}

/// The text of an element on one line, and no more of it than so many units of UTF-16.
#[must_use]
pub fn text_of(element: ElementRef<'_>, most: usize) -> String {
    let texts = element.descendants().filter_map(|node| match node.value() {
        Node::Text(text) => Some(&**text),
        _ => None,
    });
    one_line(texts, most)
}

/// An attribute without the spaces around it. A missing one is empty.
#[must_use]
pub fn attribute<'a>(element: &'a Element, name: &str) -> &'a str {
    trim(element.attr(name).unwrap_or_default())
}
