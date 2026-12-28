// SPDX-License-Identifier: Apache-2.0
//! Made-up pages of a made-up site, `shop.example.com`, for the tests of rules.

use url::Url;

use crate::{
    Alternate, Answer, Canonical, Document, FoundBy, Heading, Hop, Image, Link, ListKind, Named,
    Outcome, Page, Place, RobotsFile, RobotsMark, SiteBuilder, SiteCheck, SitemapList, Text,
    Trouble, WrittenIn,
};

/// An address of the made-up site.
#[must_use]
pub fn address(path: &str) -> Url {
    Url::parse("https://shop.example.com/")
        .and_then(|site| site.join(path))
        .expect("an address of the made-up site")
}

fn answer(status: u16) -> Answer {
    Answer {
        status,
        content_type: Some("text/html".to_owned()),
        bytes: 24_000,
        is_cut: false,
        first_byte_ms: 120,
        whole_ms: 180,
    }
}

/// A page without a fault: one title, a description, one main heading, enough words, its own canonical address,
/// described images and links to the given paths.
#[must_use]
pub fn good_page(path: &str, title: &str, links: &[&str]) -> Page {
    let mut page = Page::unanswered(address(path), FoundBy::Link, Some(1));
    page.outcome = Outcome::Read;
    page.answer = Some(answer(200));
    page.listed = true;
    let words = format!("{title} is a page of the made-up shop with words of its own. ").repeat(30);
    let document = Document {
        language: Some("en".to_owned()),
        charset: "utf-8".to_owned(),
        names_charset: true,
        titles: vec![format!("{title} for every day of the year")],
        descriptions: vec![format!(
            "{title}: what it is, what it costs, and how it reaches you, in plain words."
        )],
        canonicals: vec![Canonical {
            written: path.to_owned(),
            address: Some(address(path)),
            written_in: WrittenIn::Page,
        }],
        viewport: Some("width=device-width, initial-scale=1".to_owned()),
        sharing: ["og:title", "og:description", "og:image"]
            .into_iter()
            .map(|name| Named {
                name: name.to_owned(),
                value: title.to_owned(),
            })
            .collect(),
        headings: vec![
            Heading {
                level: 1,
                text: title.to_owned(),
            },
            Heading {
                level: 2,
                text: "Details".to_owned(),
            },
        ],
        links: links
            .iter()
            .map(|to| Link {
                address: address(to),
                anchor: format!("Go to {to}"),
                place: Place::Main,
                nofollow: false,
                is_inside: true,
            })
            .collect(),
        images: vec![Image {
            address: Some(address("/picture.png")),
            description: Some(title.to_owned()),
            has_size: true,
        }],
        text: Text {
            words: 390,
            words_of_page: 420,
            hash: format!(
                "{:032x}",
                title.len() * 7919 + title.bytes().map(usize::from).sum::<usize>()
            ),
            likeness: format!(
                "{:016x}",
                title
                    .bytes()
                    .fold(0u64, |hash, byte| hash.rotate_left(7) ^ u64::from(byte))
            ),
            content: words,
            is_cut: false,
        },
        ..Document::default()
    };
    page.document = Some(document);
    page
}

/// A page with many faults at once: no title, no description, no main heading, few words, an image without
/// description, a link without text, a broken block of data, a temporary redirect chain and a noindex mark.
#[must_use]
pub fn poor_page(path: &str) -> Page {
    let mut page = good_page(path, "Poor", &["/", "/gone"]);
    page.redirects = vec![
        Hop {
            address: address("/old-poor"),
            status: 302,
        },
        Hop {
            address: address("/older-poor"),
            status: 301,
        },
    ];
    page.asked = address("/old-poor");
    let document = page.document.as_mut().expect("a document");
    document.titles = Vec::new();
    document.descriptions = vec![String::new(), "Short.".to_owned()];
    document.headings = vec![Heading {
        level: 3,
        text: String::new(),
    }];
    document.text.words = 12;
    document.images.push(Image {
        address: Some(address("/plain.png")),
        description: None,
        has_size: false,
    });
    document.links.push(Link {
        address: address("/empty"),
        anchor: String::new(),
        place: Place::Body,
        nofollow: true,
        is_inside: true,
    });
    document.structured.push(crate::StructuredData {
        value: None,
        error: Some("expected value at line 1 column 12".to_owned()),
    });
    document.robots.push(RobotsMark {
        crawler: "robots".to_owned(),
        words: vec!["noindex".to_owned()],
        written_in: WrittenIn::Header,
    });
    document.alternates.push(Alternate {
        language: "deutsch".to_owned(),
        written: "/de/poor".to_owned(),
        address: Some(address("/de/poor")),
        written_in: WrittenIn::Page,
    });
    document.language = None;
    document.viewport = None;
    page
}

/// A page that answered 404.
#[must_use]
pub fn missing_page(path: &str) -> Page {
    let mut page = Page::unanswered(address(path), FoundBy::Link, Some(2));
    page.outcome = Outcome::Refused;
    page.answer = Some(answer(404));
    page
}

/// A page whose host gave no answer.
#[must_use]
pub fn silent_page(path: &str) -> Page {
    let mut page = Page::unanswered(address(path), FoundBy::Link, Some(2));
    page.trouble = Some(Trouble::TooSlow);
    page
}

/// The pages every rule plugin is checked with.
#[must_use]
pub fn pages() -> Vec<Page> {
    let mut orphan = good_page("/orphan", "Orphan", &["/"]);
    orphan.found_by = FoundBy::Sitemap;
    orphan.depth = None;
    let mut copy = good_page("/copy", "Boots", &["/"]);
    copy.listed = false;
    vec![
        good_page("/", "Start", &["/boots", "/copy", "/gone", "/poor"]),
        good_page("/boots", "Boots", &["/", "/silent"]),
        copy,
        poor_page("/poor"),
        missing_page("/gone"),
        silent_page("/silent"),
        orphan,
    ]
}

/// The whole made-up site, with its rules for crawlers and one sitemap.
#[must_use]
pub fn site() -> SiteCheck {
    let robots = RobotsFile {
        address: address("/robots.txt"),
        status: Some(200),
        is_closed: false,
        sitemaps: Vec::new(),
        names_crawler: false,
    };
    let sitemap = SitemapList {
        address: address("/sitemap.xml"),
        named_by: None,
        status: Some(200),
        kind: Some(ListKind::Pages),
        entries: 6,
        outside: 0,
        unreadable: 0,
        problem: None,
    };
    SiteBuilder::new(Some(robots), vec![sitemap], true, true).of_pages(&pages())
}
