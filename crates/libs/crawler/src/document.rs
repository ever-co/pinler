// SPDX-License-Identifier: Apache-2.0
//! Reads the facts of an HTML page in one pass.
//!
//! The page is read as a row of tags and texts and never as a tree, so a page of any shape takes the time of its
//! length. What a tree would add, the part of the page something stands in, follows from the tags that are open.

mod open;

use std::borrow::Cow;

use ever_pinler_audit_rule_api::{
    Alternate, Canonical, Document, Heading, Image, Link, Named, Part, PartKind, RobotsMark,
    StructuredData, WrittenIn,
};
use html5gum::{DefaultEmitter, StartTag, Token, Tokenizer};
use url::Url;

use crate::address;
use crate::charset::decode;
use crate::headers;
use crate::prose::{Prose, one_line};
use open::{Bucket, OpenTags, is_block};

/// How much of each list is kept. A page that holds more says so in [`Document::cut`].
pub mod most {
    /// Links.
    pub const LINKS: usize = 5_000;
    /// Links nobody can read.
    pub const UNREADABLE: usize = 20;
    /// Images.
    pub const IMAGES: usize = 2_000;
    /// Files the page loads.
    pub const PARTS: usize = 500;
    /// Headings.
    pub const HEADINGS: usize = 500;
    /// Blocks of data for machines.
    pub const STRUCTURED: usize = 32;
    /// Bytes of all blocks of data for machines together.
    pub const STRUCTURED_BYTES: usize = 512 * 1024;
    /// Titles, descriptions, canonical addresses, marks.
    pub const REPEATED: usize = 10;
    /// Other languages.
    pub const ALTERNATES: usize = 300;
    /// Names for sharing.
    pub const SHARING: usize = 60;
    /// Characters of a title, a description, a heading or a value.
    pub const LINE: usize = 1_000;
    /// Characters of the text of a link.
    pub const ANCHOR: usize = 200;
}

/// The answer a page is read from.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    /// The address that answered.
    pub address: &'a Url,
    /// The headers of the answer, names in lower case.
    pub headers: &'a [(String, String)],
    /// The body.
    pub body: &'a [u8],
}

/// Reads a page. `is_inside` says whether an address is one the crawl may read.
#[must_use]
pub fn read(source: Source<'_>, is_inside: &dyn Fn(&Url) -> bool) -> Document {
    let content_type = source
        .headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .map(|(_, value)| value.as_str());
    let decoded = decode(source.body, content_type);
    let mut reading = Reading::of(source, is_inside);
    let mut emitter = DefaultEmitter::default();
    emitter.naively_switch_states(true);
    for token in Tokenizer::new_with_emitter(&*decoded.text, emitter) {
        let Ok(token) = token;
        reading.take(&token);
    }
    reading.finish(decoded.charset, decoded.is_named)
}

/// A text that is read until its tag closes.
#[derive(Debug, Default)]
struct Caption {
    text: String,
    /// What stands in for a text that is empty: the description of an image, or a label.
    instead: String,
}

impl Caption {
    fn push(&mut self, text: &str) {
        let is_long = self.text.len() > most::LINE * 4;
        if !is_long {
            self.text.push_str(text);
        }
    }

    fn finish(self, longest: usize) -> String {
        let text = one_line(&self.text, longest);
        if text.is_empty() {
            return one_line(&self.instead, longest);
        }
        text
    }
}

struct Reading<'a> {
    page: &'a Url,
    base: Url,
    has_base: bool,
    is_inside: &'a dyn Fn(&Url) -> bool,
    open: OpenTags,
    found: Found,
    main: Prose,
    rest: Prose,
    menus: Prose,
    title: Option<Caption>,
    heading: Option<(u8, Caption)>,
    link: Option<(Option<Link>, Caption)>,
    data: Option<String>,
    data_bytes: usize,
}

#[derive(Default)]
struct Found {
    language: Option<String>,
    titles: Vec<String>,
    descriptions: Vec<String>,
    canonicals: Vec<Canonical>,
    robots: Vec<RobotsMark>,
    viewport: Option<String>,
    refresh: Option<String>,
    alternates: Vec<Alternate>,
    sharing: Vec<Named>,
    headings: Vec<Heading>,
    links: Vec<Link>,
    unreadable_links: Vec<String>,
    images: Vec<Image>,
    parts: Vec<Part>,
    structured: Vec<StructuredData>,
    scripts: u32,
    cut: Vec<String>,
}

/// Adds to a list that keeps only so many, and says once that it was cut.
fn keep<T>(list: &mut Vec<T>, item: T, most: usize, name: &str, cut: &mut Vec<String>) {
    if list.len() < most {
        list.push(item);
    } else if !cut.iter().any(|known| known == name) {
        cut.push(name.to_owned());
    }
}

fn text_of(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

fn attribute<'t>(tag: &'t StartTag<()>, name: &str) -> Option<Cow<'t, str>> {
    let value = tag.attributes.get(name.as_bytes())?;
    Some(text_of(value))
}

fn attribute_line(tag: &StartTag<()>, name: &str) -> String {
    let value = attribute(tag, name).unwrap_or_default();
    one_line(&value, most::LINE)
}

fn heading_level(name: &str) -> Option<u8> {
    let level: u8 = name.strip_prefix('h')?.parse().ok()?;
    (1..=6).contains(&level).then_some(level)
}

impl<'a> Reading<'a> {
    fn of(source: Source<'a>, is_inside: &'a dyn Fn(&Url) -> bool) -> Self {
        let mut found = Found::default();
        for (name, value) in source.headers {
            match name.as_str() {
                "x-robots-tag" => found.robots.extend(headers::robots_mark(value)),
                "link" => {
                    let said = headers::links(value, source.address);
                    found.canonicals.extend(said.canonicals);
                    found.alternates.extend(said.alternates);
                }
                _ => {}
            }
        }
        found.robots.truncate(most::REPEATED);
        found.canonicals.truncate(most::REPEATED);
        found.alternates.truncate(most::ALTERNATES);
        Self {
            page: source.address,
            base: source.address.clone(),
            has_base: false,
            is_inside,
            open: OpenTags::default(),
            found,
            main: Prose::default(),
            rest: Prose::default(),
            menus: Prose::default(),
            title: None,
            heading: None,
            link: None,
            data: None,
            data_bytes: 0,
        }
    }

    fn take(&mut self, token: &Token<()>) {
        match token {
            Token::StartTag(tag) => self.start(tag),
            Token::EndTag(tag) => self.end(&text_of(&tag.name)),
            Token::String(text) => self.text(&text_of(text)),
            _ => {}
        }
    }

    fn start(&mut self, tag: &StartTag<()>) {
        let name = text_of(&tag.name).into_owned();
        if is_block(&name) {
            self.end_line();
        }
        self.open.start(&name, tag);
        if !self.open.is_template() {
            self.read_start(&name, tag);
        }
    }

    fn read_start(&mut self, name: &str, tag: &StartTag<()>) {
        match name {
            "html" if self.found.language.is_none() => self.found.language = language(tag),
            "base" => self.set_base(tag),
            "title" if !self.open.is_drawing() => self.title = Some(Caption::default()),
            "meta" => self.meta(tag),
            "link" => self.relation(tag),
            "a" | "area" => self.start_link(name, tag),
            "img" => self.image(tag),
            "script" => self.script(tag),
            "iframe" | "frame" => self.part(PartKind::Frame, tag, "src"),
            "video" | "audio" | "source" => self.part(PartKind::Media, tag, "src"),
            "form" => self.part(PartKind::Form, tag, "action"),
            _ => self.start_heading(name),
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "title" => self.end_title(),
            "a" => self.end_link(),
            "script" => self.end_data(),
            _ if heading_level(name).is_some() => self.end_heading(),
            _ => {}
        }
        if is_block(name) {
            self.end_line();
        }
        self.open.end(name);
    }

    fn text(&mut self, text: &str) {
        if let Some(data) = &mut self.data {
            data.push_str(text);
            return;
        }
        if let Some(title) = &mut self.title {
            title.push(text);
            return;
        }
        if self.open.is_template() || self.open.is_drawing() || self.open.is_code() {
            return;
        }
        if let Some((_, caption)) = &mut self.heading {
            caption.push(text);
        }
        if let Some((_, caption)) = &mut self.link {
            caption.push(text);
        }
        if !self.open.is_hidden() {
            self.prose().push(text);
        }
    }

    fn prose(&mut self) -> &mut Prose {
        match self.open.bucket() {
            Bucket::Main => &mut self.main,
            Bucket::Rest => &mut self.rest,
            Bucket::Menus => &mut self.menus,
        }
    }

    /// A block begins or ends: the words on both sides of it stand apart.
    fn end_line(&mut self) {
        self.main.end_line();
        self.rest.end_line();
        self.menus.end_line();
        if let Some((_, caption)) = &mut self.heading {
            caption.push(" ");
        }
        if let Some((_, caption)) = &mut self.link {
            caption.push(" ");
        }
    }

    fn set_base(&mut self, tag: &StartTag<()>) {
        let named = attribute(tag, "href").and_then(|href| self.page.join(href.trim()).ok());
        if let Some(base) = named.filter(|_| !self.has_base) {
            self.base = base;
            self.has_base = true;
        }
    }

    fn end_title(&mut self) {
        if let Some(title) = self.title.take() {
            let title = title.finish(most::LINE);
            let found = &mut self.found;
            keep(
                &mut found.titles,
                title,
                most::REPEATED,
                "titles",
                &mut found.cut,
            );
        }
    }

    fn meta(&mut self, tag: &StartTag<()>) {
        let name = attribute(tag, "name").or_else(|| attribute(tag, "property"));
        let name = name.unwrap_or_default().trim().to_ascii_lowercase();
        let content = attribute_line(tag, "content");
        let found = &mut self.found;
        let refreshes = attribute(tag, "http-equiv")
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("refresh"));
        if refreshes {
            found.refresh.get_or_insert(content);
            return;
        }
        let speaks_to_crawler = name == "robots" || (name.contains("bot") && !name.contains(':'));
        if speaks_to_crawler {
            if let Some(mark) = headers::mark(&name, &content, WrittenIn::Page) {
                let list = &mut found.robots;
                keep(list, mark, most::REPEATED, "robots", &mut found.cut);
            }
            return;
        }
        if name == "description" {
            let list = &mut found.descriptions;
            keep(
                list,
                content,
                most::REPEATED,
                "descriptions",
                &mut found.cut,
            );
        } else if name == "viewport" {
            found.viewport.get_or_insert(content);
        } else if name.starts_with("og:") || name.starts_with("twitter:") {
            let named = Named {
                name,
                value: content,
            };
            let list = &mut found.sharing;
            keep(list, named, most::SHARING, "sharing", &mut found.cut);
        }
    }

    fn relation(&mut self, tag: &StartTag<()>) {
        let kinds = attribute(tag, "rel")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let has_kind = |kind: &str| kinds.split_ascii_whitespace().any(|one| one == kind);
        if has_kind("stylesheet") {
            self.part(PartKind::Style, tag, "href");
            return;
        }
        let written = attribute_line(tag, "href");
        let address = address::read(&written, &self.base).filter(|_| !written.is_empty());
        let found = &mut self.found;
        if has_kind("canonical") {
            let canonical = Canonical {
                written,
                address,
                written_in: WrittenIn::Page,
            };
            let list = &mut found.canonicals;
            keep(
                list,
                canonical,
                most::REPEATED,
                "canonicals",
                &mut found.cut,
            );
            return;
        }
        let language = attribute(tag, "hreflang").filter(|_| has_kind("alternate"));
        if let Some(language) = language {
            let alternate = Alternate {
                language: one_line(&language, 40),
                written,
                address,
                written_in: WrittenIn::Page,
            };
            let list = &mut found.alternates;
            keep(
                list,
                alternate,
                most::ALTERNATES,
                "alternates",
                &mut found.cut,
            );
        }
    }

    fn start_link(&mut self, name: &str, tag: &StartTag<()>) {
        self.end_link();
        let Some(written) = attribute(tag, "href") else {
            return;
        };
        let mut caption = Caption::default();
        for label in ["aria-label", "title", "alt"] {
            if caption.instead.is_empty() {
                caption.instead = attribute_line(tag, label);
            }
        }
        let link = self.link_to(&written, tag);
        self.link = Some((link, caption));
        if name == "area" {
            self.end_link();
        }
    }

    fn link_to(&mut self, written: &str, tag: &StartTag<()>) -> Option<Link> {
        let Some(address) = address::read(written, &self.base) else {
            if !address::is_other_kind(written) {
                let written = one_line(written, most::ANCHOR);
                let found = &mut self.found;
                let list = &mut found.unreadable_links;
                keep(
                    list,
                    written,
                    most::UNREADABLE,
                    "unreadable_links",
                    &mut found.cut,
                );
            }
            return None;
        };
        let kinds = attribute(tag, "rel")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mut kinds = kinds.split_ascii_whitespace();
        Some(Link {
            is_inside: (self.is_inside)(&address),
            address,
            anchor: String::new(),
            place: self.open.place(),
            nofollow: kinds.any(|kind| matches!(kind, "nofollow" | "sponsored" | "ugc")),
        })
    }

    fn end_link(&mut self) {
        let Some((link, caption)) = self.link.take() else {
            return;
        };
        let Some(mut link) = link else {
            return;
        };
        link.anchor = caption.finish(most::ANCHOR);
        let found = &mut self.found;
        keep(&mut found.links, link, most::LINKS, "links", &mut found.cut);
    }

    fn image(&mut self, tag: &StartTag<()>) {
        let description = attribute(tag, "alt").map(|alt| one_line(&alt, most::LINE));
        if let Some(description) = &description {
            if let Some((_, caption)) = &mut self.heading {
                caption.instead.get_or_insert_text(description);
            }
            if let Some((_, caption)) = &mut self.link {
                caption.instead.get_or_insert_text(description);
            }
        }
        // Pages that load an image late keep its address beside an empty picture.
        let written = ["src", "data-src", "data-lazy-src"]
            .into_iter()
            .filter_map(|name| attribute(tag, name));
        let mut addresses = written.filter_map(|text| address::read(&text, &self.base));
        let image = Image {
            address: addresses.next(),
            description,
            has_size: attribute(tag, "width").is_some() && attribute(tag, "height").is_some(),
        };
        let found = &mut self.found;
        keep(
            &mut found.images,
            image,
            most::IMAGES,
            "images",
            &mut found.cut,
        );
    }

    fn script(&mut self, tag: &StartTag<()>) {
        let kind = attribute(tag, "type").unwrap_or_default();
        let kind = kind.split(';').next().unwrap_or_default();
        let kind = kind.trim().to_ascii_lowercase();
        if kind == "application/ld+json" {
            self.data = Some(String::new());
            return;
        }
        let runs = kind.is_empty() || kind == "module" || kind.ends_with("javascript");
        if runs {
            self.found.scripts = self.found.scripts.saturating_add(1);
            self.part(PartKind::Script, tag, "src");
        }
    }

    fn end_data(&mut self) {
        let Some(data) = self.data.take() else {
            return;
        };
        self.data_bytes = self.data_bytes.saturating_add(data.len());
        let has_room = self.data_bytes <= most::STRUCTURED_BYTES;
        let most = if has_room { most::STRUCTURED } else { 0 };
        let found = &mut self.found;
        let read = structured(&data);
        keep(
            &mut found.structured,
            read,
            most,
            "structured",
            &mut found.cut,
        );
    }

    fn part(&mut self, kind: PartKind, tag: &StartTag<()>, name: &str) {
        let written = attribute(tag, name).filter(|text| !text.trim().is_empty());
        let address = written.and_then(|text| address::read(&text, &self.base));
        if let Some(address) = address {
            let found = &mut self.found;
            let part = Part { kind, address };
            keep(&mut found.parts, part, most::PARTS, "parts", &mut found.cut);
        }
    }

    fn start_heading(&mut self, name: &str) {
        if let Some(level) = heading_level(name) {
            self.end_heading();
            self.heading = Some((level, Caption::default()));
        }
    }

    fn end_heading(&mut self) {
        if let Some((level, caption)) = self.heading.take() {
            let heading = Heading {
                level,
                text: caption.finish(most::LINE),
            };
            let found = &mut self.found;
            keep(
                &mut found.headings,
                heading,
                most::HEADINGS,
                "headings",
                &mut found.cut,
            );
        }
    }

    /// A page may end in the middle of anything.
    fn finish(mut self, charset: String, names_charset: bool) -> Document {
        self.end_title();
        self.end_link();
        self.end_heading();
        self.end_data();
        let words = self.main.words() + self.rest.words() + self.menus.words();
        let main = if self.main.words() > 0 {
            self.main
        } else {
            self.rest
        };
        let found = self.found;
        Document {
            language: found.language,
            charset,
            names_charset,
            titles: found.titles,
            descriptions: found.descriptions,
            canonicals: found.canonicals,
            robots: found.robots,
            viewport: found.viewport,
            refresh: found.refresh,
            alternates: found.alternates,
            sharing: found.sharing,
            headings: found.headings,
            links: found.links,
            unreadable_links: found.unreadable_links,
            images: found.images,
            parts: found.parts,
            structured: found.structured,
            text: main.finish(words),
            scripts: found.scripts,
            cut: found.cut,
        }
    }
}

/// Keeps the first text that was given.
trait FirstText {
    fn get_or_insert_text(&mut self, text: &str);
}

impl FirstText for String {
    fn get_or_insert_text(&mut self, text: &str) {
        if self.is_empty() {
            text.clone_into(self);
        }
    }
}

fn language(tag: &StartTag<()>) -> Option<String> {
    let language = attribute_line(tag, "lang");
    (!language.is_empty()).then_some(language)
}

fn structured(data: &str) -> StructuredData {
    match serde_json::from_str(data.trim()) {
        Ok(value) => StructuredData {
            value: Some(value),
            error: None,
        },
        Err(error) => StructuredData {
            value: None,
            error: Some(error.to_string()),
        },
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use ever_pinler_audit_rule_api::Place;

    use super::*;

    const PAGE: &str = "https://example.com/shop/shoes";

    fn read_with(html: &str, headers: &[(String, String)]) -> Document {
        let page = Url::parse(PAGE).expect("an address");
        let source = Source {
            address: &page,
            headers,
            body: html.as_bytes(),
        };
        read(source, &|url| url.host_str() == Some("example.com"))
    }

    fn read_page(html: &str) -> Document {
        read_with(html, &[])
    }

    /// The part of the page each link stands in.
    pub(crate) fn places(html: &str) -> Vec<Place> {
        let links = read_page(html).links;
        links.into_iter().map(|link| link.place).collect()
    }

    #[test]
    fn the_head_of_a_page_is_read() {
        let html = r#"<!doctype html><html lang="pt-BR"><head>
            <title> Red &amp; blue
              shoes </title><title></title>
            <meta name="Description" content=" Shoes for &quot;every&quot; day ">
            <meta name=robots content="NOINDEX, follow"><meta name="googlebot" content="nosnippet">
            <meta name=viewport content="width=device-width">
            <meta http-equiv="refresh" content="5; url=/other">
            <meta property="og:title" content="Shoes"><meta name="twitter:card" content="summary">
            <link rel="canonical" href="/shop/shoes?ref=1">
            <link rel="alternate" hreflang="de" href="https://example.com/de/schuhe">
            <link rel="stylesheet" href="/site.css"></head><body><svg><title>An icon</title></svg>"#;
        let document = read_page(html);
        assert_eq!(document.language.as_deref(), Some("pt-BR"));
        assert_eq!(document.titles, ["Red & blue shoes", ""]);
        assert_eq!(document.descriptions, ["Shoes for \"every\" day"]);
        let marks: Vec<(&str, &[String])> = document
            .robots
            .iter()
            .map(|mark| (mark.crawler.as_str(), mark.words.as_slice()))
            .collect();
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0].0, "robots");
        assert!(document.robots[0].keeps_out());
        assert_eq!(marks[1].1, ["nosnippet"]);
        assert_eq!(document.viewport.as_deref(), Some("width=device-width"));
        assert_eq!(document.refresh.as_deref(), Some("5; url=/other"));
        assert_eq!(document.sharing.len(), 2);
        let canonical = document.canonicals[0].address.as_ref().map(Url::as_str);
        assert_eq!(canonical, Some("https://example.com/shop/shoes?ref=1"));
        assert_eq!(document.alternates[0].language, "de");
        assert_eq!(document.parts[0].kind, PartKind::Style);
        assert_eq!(document.charset, "utf-8");
        assert!(!document.names_charset);
    }

    #[test]
    fn headers_say_what_the_page_does_not() {
        let headers = [
            ("content-type".into(), "text/html; charset=utf-8".into()),
            ("x-robots-tag".into(), "noindex".into()),
            (
                "link".into(),
                "<https://example.com/a>; rel=canonical".into(),
            ),
        ];
        let document = read_with("<title>A</title>", &headers);
        assert!(document.names_charset);
        assert_eq!(document.robots[0].written_in, WrittenIn::Header);
        assert_eq!(document.canonicals[0].written_in, WrittenIn::Header);
    }

    #[test]
    fn links_are_read_with_their_text_and_place() {
        let html = r#"<base href="/catalog/"><nav><a href="../">Home</a></nav>
            <p>See <a href="boots#size" rel="nofollow ugc"><b>warm</b> boots</a> and
            <a href="https://other.example/"><img src="logo.png" alt="Partner"></a>
            <a href="/a" aria-label="Open the list"></a><a href="mailto:a@example.com">Mail</a>
            <a href="http://[broken/">Broken</a><a name="top">No link</a><a href="/b">Unended"#;
        let document = read_page(html);
        let links: Vec<(&str, &str, Place, bool, bool)> = document
            .links
            .iter()
            .map(|link| {
                (
                    link.address.as_str(),
                    link.anchor.as_str(),
                    link.place,
                    link.nofollow,
                    link.is_inside,
                )
            })
            .collect();
        assert_eq!(
            links,
            [
                (
                    "https://example.com/",
                    "Home",
                    Place::Navigation,
                    false,
                    true
                ),
                (
                    "https://example.com/catalog/boots",
                    "warm boots",
                    Place::Body,
                    true,
                    true
                ),
                (
                    "https://other.example/",
                    "Partner",
                    Place::Body,
                    false,
                    false
                ),
                (
                    "https://example.com/a",
                    "Open the list",
                    Place::Body,
                    false,
                    true
                ),
                ("https://example.com/b", "Unended", Place::Body, false, true),
            ]
        );
        assert_eq!(document.unreadable_links, ["http://[broken/"]);
        let image = document.images[0].address.as_ref().map(Url::as_str);
        assert_eq!(image, Some("https://example.com/catalog/logo.png"));
    }

    #[test]
    fn headings_keep_their_order_and_level() {
        let html = "<h1>Shoes <small>2026</small></h1><h3></h3><h2><img alt='Logo'></h2><h4>Open";
        let headings: Vec<(u8, String)> = read_page(html)
            .headings
            .into_iter()
            .map(|heading| (heading.level, heading.text))
            .collect();
        let expected = [(1, "Shoes 2026"), (3, ""), (2, "Logo"), (4, "Open")];
        let expected: Vec<(u8, String)> = expected
            .into_iter()
            .map(|(level, text)| (level, text.to_owned()))
            .collect();
        assert_eq!(headings, expected);
    }

    #[test]
    fn the_main_text_leaves_menus_scripts_and_hidden_parts_out() {
        let html = r#"<header>Brand menu</header><main><h1>Boots</h1><p>Warm boots for
            winter.<script>var hidden = "words";</script><style>p{}</style>
            <div hidden>secret text</div><span style="display: none">gone</span>
            <template><p>later</p></template><select><option>Size</option></select></p>
            <aside>Related</aside></main><footer>Contact us</footer>"#;
        let text = read_page(html).text;
        assert_eq!(text.content, "Boots\nWarm boots for winter.");
        assert_eq!(text.words, 5);
        assert_eq!(text.words_of_page, 10);
    }

    #[test]
    fn a_page_without_a_main_part_counts_all_but_its_menus() {
        let html = "<nav>Menu</nav><div><p>One</p><p>two</p></div><article>three</article>";
        let text = read_page(html).text;
        assert_eq!(text.content, "One\ntwo\nthree");
        assert_eq!((text.words, text.words_of_page), (3, 4));
    }

    #[test]
    fn data_for_machines_is_read_or_said_to_be_broken() {
        let html = r#"<script type="application/ld+json">{"@type": "Product", "name": "Boots"}</script>
            <script type="Application/LD+JSON; charset=utf-8">{"@type": </script>
            <script src="/app.js"></script><script>run()</script><script type="text/template">x</script>"#;
        let document = read_page(html);
        assert_eq!(document.structured.len(), 2);
        let first = document.structured[0].value.as_ref();
        assert_eq!(
            first.and_then(|value| value["name"].as_str()),
            Some("Boots")
        );
        assert!(document.structured[1].error.is_some());
        assert_eq!(document.scripts, 2);
        assert_eq!(document.parts.len(), 1);
    }

    #[test]
    fn lists_are_cut_and_say_so() {
        let html = "<a href=/a>a</a>".repeat(most::LINKS + 5);
        let document = read_page(&html);
        assert_eq!(document.links.len(), most::LINKS);
        assert_eq!(document.cut, ["links"]);
    }

    #[test]
    fn broken_markup_is_read_as_a_browser_would() {
        let html = "<p>One<p>Two <b>bold<i>both</b> after</i><div>Three</span></div><<<>>>Four";
        let text = read_page(html).text;
        assert_eq!(text.content, "One\nTwo boldboth after\nThree\n<<<>>>Four");
    }
}
