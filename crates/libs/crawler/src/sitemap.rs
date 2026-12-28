// SPDX-License-Identifier: Apache-2.0
//! The lists in which a site names its pages: XML sitemaps, indexes of sitemaps, and plain lists of addresses.

use std::io::{BufRead, BufReader};

pub use ever_pinler_audit_rule_api::ListKind;
use flate2::bufread::MultiGzDecoder;
use quick_xml::NsReader;
use quick_xml::events::Event;
use quick_xml::name::ResolveResult;

use crate::address::LONGEST_ADDRESS;

/// The largest list the standard allows, unpacked.
pub const MOST_BYTES: u64 = 50 * 1024 * 1024;
/// The most entries the standard allows in one list.
pub const MOST_ENTRIES: usize = 50_000;
const DEEPEST: usize = 64;
const SITEMAPS_ORG: &str = "http://www.sitemaps.org/schemas/sitemap/0.9";

/// One entry of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The address as it was written. None: the entry names none that can be read.
    pub address: Option<String>,
    /// When the page changed last, as it was written.
    pub changed: Option<String>,
}

/// Why a list cannot be read to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Unreadable {
    /// It is neither a sitemap nor a list of addresses.
    #[error("The response is not a supported, well-formed XML sitemap.")]
    NoSitemap,
    /// It begins with a document type, which a sitemap never needs.
    #[error("Sitemaps containing a document type declaration are unsupported.")]
    DocumentType,
    /// It is longer than the standard allows.
    #[error("Sitemap exceeds the XML byte limit.")]
    TooLarge,
    /// It holds more entries than the standard allows.
    #[error("Sitemap entry limit reached.")]
    TooManyEntries,
}

/// Reads a list entry by entry, so a list of any length needs the memory of one. It answers what the list holds;
/// entries that came before a mistake were given already.
///
/// # Errors
///
/// The list cannot be read to its end.
pub fn read(body: &[u8], each: &mut dyn FnMut(ListKind, Entry)) -> Result<ListKind, Unreadable> {
    let is_packed = body.starts_with(&[0x1f, 0x8b]);
    if is_packed {
        return read_unpacked(BufReader::new(MultiGzDecoder::new(body)), each);
    }
    read_unpacked(body, each)
}

fn read_unpacked(
    source: impl BufRead,
    each: &mut dyn FnMut(ListKind, Entry),
) -> Result<ListKind, Unreadable> {
    let mut source = source.take(MOST_BYTES + 1);
    let start = source.fill_buf().map_err(|_| Unreadable::NoSitemap)?;
    let is_list = starts_with_address(start);
    if is_list {
        return read_lines(source, each);
    }
    read_xml(source, each)
}

fn starts_with_address(start: &[u8]) -> bool {
    let start = start.strip_prefix(b"\xef\xbb\xbf").unwrap_or(start);
    let text = start.trim_ascii_start();
    text.starts_with(b"http://") || text.starts_with(b"https://")
}

fn read_lines(
    source: impl BufRead,
    each: &mut dyn FnMut(ListKind, Entry),
) -> Result<ListKind, Unreadable> {
    let mut entries = 0;
    for line in source.lines() {
        let line = line.map_err(|_| Unreadable::NoSitemap)?;
        let address = line.trim_start_matches('\u{feff}').trim();
        if address.is_empty() {
            continue;
        }
        entries += 1;
        if entries > MOST_ENTRIES {
            return Err(Unreadable::TooManyEntries);
        }
        let is_short = address.len() <= LONGEST_ADDRESS;
        let entry = Entry {
            address: is_short.then(|| address.to_owned()),
            changed: None,
        };
        each(ListKind::Pages, entry);
    }
    Ok(ListKind::Pages)
}

/// Where the reader stands. Only `<url><loc>` and `<sitemap><loc>` in the language of the root name a page: an
/// extension has a `<loc>` of its own, for example for images.
#[derive(Default)]
struct Walk {
    kind: Option<ListKind>,
    root: String,
    depth: usize,
    entry: Option<Draft>,
    field: Option<Field>,
    entries: usize,
}

#[derive(Default)]
struct Draft {
    address: Option<String>,
    changed: Option<String>,
    is_wrong: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Address,
    Changed,
}

impl Walk {
    fn open(&mut self, language: &str, name: &str) -> Result<(), Unreadable> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(Unreadable::NoSitemap);
        }
        let is_own = language == self.root;
        match self.depth {
            1 => self.begin(language, name)?,
            2 if is_own && Some(name) == self.entry_name() => self.entry = Some(Draft::default()),
            3 if is_own => self.begin_field(name),
            _ if self.field == Some(Field::Address) => self.spoil(),
            _ => {}
        }
        Ok(())
    }

    fn begin(&mut self, language: &str, name: &str) -> Result<(), Unreadable> {
        let kind = match name {
            "urlset" => ListKind::Pages,
            "sitemapindex" => ListKind::Lists,
            _ => return Err(Unreadable::NoSitemap),
        };
        let is_known = language.is_empty() || language == SITEMAPS_ORG;
        if self.kind.is_some() || !is_known {
            return Err(Unreadable::NoSitemap);
        }
        self.kind = Some(kind);
        language.clone_into(&mut self.root);
        Ok(())
    }

    fn entry_name(&self) -> Option<&'static str> {
        self.kind.map(|kind| match kind {
            ListKind::Pages => "url",
            ListKind::Lists => "sitemap",
        })
    }

    fn begin_field(&mut self, name: &str) {
        let Some(entry) = &mut self.entry else {
            return;
        };
        match name {
            "loc" => {
                // Two addresses in one entry: nobody knows which one is meant.
                entry.is_wrong |= entry.address.is_some();
                entry.address = Some(String::new());
                self.field = Some(Field::Address);
            }
            "lastmod" => {
                entry.changed = Some(String::new());
                self.field = Some(Field::Changed);
            }
            _ => {}
        }
    }

    fn spoil(&mut self) {
        if let Some(entry) = &mut self.entry {
            entry.is_wrong = true;
        }
    }

    fn text(&mut self, text: &str) {
        let Some((entry, field)) = self.entry.as_mut().zip(self.field) else {
            return;
        };
        let kept = match field {
            Field::Address => &mut entry.address,
            Field::Changed => &mut entry.changed,
        };
        let Some(kept) = kept else {
            return;
        };
        if kept.len() + text.len() > LONGEST_ADDRESS {
            entry.is_wrong = true;
            return;
        }
        kept.push_str(text);
    }

    fn close(&mut self, each: &mut dyn FnMut(ListKind, Entry)) -> Result<(), Unreadable> {
        match self.depth {
            0 => return Err(Unreadable::NoSitemap),
            2 => self.finish_entry(each)?,
            3 => self.field = None,
            _ => {}
        }
        self.depth -= 1;
        Ok(())
    }

    fn finish_entry(&mut self, each: &mut dyn FnMut(ListKind, Entry)) -> Result<(), Unreadable> {
        let Some((draft, kind)) = self.entry.take().zip(self.kind) else {
            return Ok(());
        };
        self.entries += 1;
        if self.entries > MOST_ENTRIES {
            return Err(Unreadable::TooManyEntries);
        }
        let address = draft.address.map(|address| address.trim().to_owned());
        let entry = Entry {
            address: address.filter(|address| !address.is_empty() && !draft.is_wrong),
            changed: draft.changed.map(|changed| changed.trim().to_owned()),
        };
        each(kind, entry);
        Ok(())
    }
}

fn read_xml(
    source: impl BufRead,
    each: &mut dyn FnMut(ListKind, Entry),
) -> Result<ListKind, Unreadable> {
    let mut reader = NsReader::from_reader(source);
    reader.config_mut().expand_empty_elements = true;
    let mut walk = Walk::default();
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        if reader.buffer_position() > MOST_BYTES {
            return Err(Unreadable::TooLarge);
        }
        let (language, event) = reader
            .read_resolved_event_into(&mut buffer)
            .map_err(|_| Unreadable::NoSitemap)?;
        match event {
            Event::DocType(_) => return Err(Unreadable::DocumentType),
            Event::Start(tag) => {
                let language = match language {
                    ResolveResult::Bound(namespace) => namespace.into_inner().to_owned(),
                    _ => String::new(),
                };
                walk.open(&language, tag.local_name().as_ref())?;
            }
            Event::End(_) => walk.close(each)?,
            Event::Text(text) => {
                walk.text(&text.xml10_content());
            }
            Event::CData(text) => {
                walk.text(&text.xml10_content());
            }
            Event::GeneralRef(name) => {
                let text = character(&name).ok_or(Unreadable::NoSitemap)?;
                walk.text(&text);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let is_whole = walk.depth == 0;
    walk.kind.filter(|_| is_whole).ok_or(Unreadable::NoSitemap)
}

/// The character a reference such as `&amp;` or `&#38;` stands for.
fn character(name: &quick_xml::events::BytesRef<'_>) -> Option<String> {
    if let Some(character) = name.resolve_char_ref().ok()? {
        return Some(character.to_string());
    }
    quick_xml::escape::resolve_xml_entity(&name.xml10_content()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn addresses(body: &[u8]) -> (Result<ListKind, Unreadable>, Vec<Option<String>>) {
        let mut found = Vec::new();
        let ended = read(body, &mut |_, entry| found.push(entry.address));
        (ended, found)
    }

    const PAGES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">
  <url><loc> https://example.com/a?x=1&amp;y=2 </loc><lastmod>2026-01-02</lastmod>
    <image:image><image:loc>https://example.com/a.png</image:loc></image:image></url>
  <url><loc><![CDATA[https://example.com/b]]></loc></url>
  <url><changefreq>daily</changefreq></url>
  <url><loc>https://example.com/c</loc><loc>https://example.com/d</loc></url>
  <url><loc>https://example.com/<b>e</b></loc></url>
  <other><loc>https://example.com/f</loc></other>
</urlset>"#;

    #[test]
    fn a_list_of_pages_names_each_page_once() {
        let (kind, found) = addresses(PAGES.as_bytes());
        assert_eq!(kind, Ok(ListKind::Pages));
        let named = |path: &str| Some(format!("https://example.com/{path}"));
        assert_eq!(found, [named("a?x=1&y=2"), named("b"), None, None, None]);
    }

    #[test]
    fn it_says_when_a_page_changed() {
        let mut changed = Vec::new();
        read(PAGES.as_bytes(), &mut |_, entry| {
            changed.push(entry.changed);
        })
        .expect("a list");
        assert_eq!(changed[0].as_deref(), Some("2026-01-02"));
        assert_eq!(changed[1], None);
    }

    #[test]
    fn an_index_names_other_lists() {
        let index = "<sitemapindex><sitemap><loc>https://example.com/1.xml</loc></sitemap><sitemap><loc>https://example.com/2.xml.gz</loc></sitemap></sitemapindex>";
        let (kind, found) = addresses(index.as_bytes());
        assert_eq!(kind, Ok(ListKind::Lists));
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn a_packed_list_and_a_plain_one_are_read_too() {
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(PAGES.as_bytes()).expect("in memory");
        let packed = packed.finish().expect("in memory");
        assert_eq!(addresses(&packed), addresses(PAGES.as_bytes()));

        let plain = "\u{feff}https://example.com/a\r\n\r\nhttps://example.com/b\n";
        let (kind, found) = addresses(plain.as_bytes());
        assert_eq!((kind, found.len()), (Ok(ListKind::Pages), 2));
        assert_eq!(found[0].as_deref(), Some("https://example.com/a"));
    }

    #[test]
    fn what_is_no_list_is_refused() {
        let refused = |body: &str| addresses(body.as_bytes()).0.expect_err("no list");
        let doctype = "<!DOCTYPE urlset [<!ENTITY a \"b\">]><urlset/>";
        assert_eq!(refused(doctype), Unreadable::DocumentType);
        for body in [
            "",
            "<html><body>Not found</body></html>",
            "<urlset><url><loc>https://example.com/a</loc></url>",
            "<urlset><url></urlset>",
            "<urlset>&unknown;</urlset>",
            "<urlset xmlns=\"https://example.com/other\"/>",
        ] {
            assert_eq!(refused(body), Unreadable::NoSitemap, "{body}");
        }
        let deep = format!("<urlset>{}", "<a>".repeat(DEEPEST));
        assert_eq!(refused(&deep), Unreadable::NoSitemap);
    }

    #[test]
    fn entries_before_a_mistake_count() {
        let broken = "<urlset><url><loc>https://example.com/a</loc></url><url>";
        assert_eq!(addresses(broken.as_bytes()).1.len(), 1);
    }

    #[test]
    fn a_list_ends_where_the_standard_ends_it() {
        let many = "https://example.com/a\n".repeat(MOST_ENTRIES + 1);
        let (ended, found) = addresses(many.as_bytes());
        assert_eq!(ended, Err(Unreadable::TooManyEntries));
        assert_eq!(found.len(), MOST_ENTRIES);

        // 60 MB of spaces pack into a few kilobytes.
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(b"<urlset>").expect("in memory");
        let piece = vec![b' '; 1024 * 1024];
        for _ in 0..60 {
            packed.write_all(&piece).expect("in memory");
        }
        let packed = packed.finish().expect("in memory");
        let ended = addresses(&packed).0;
        assert!(matches!(
            ended,
            Err(Unreadable::TooLarge | Unreadable::NoSitemap)
        ));
    }
}
