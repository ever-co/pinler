// SPDX-License-Identifier: Apache-2.0
//! What is kept of a cited page: its text, when it was published and who wrote it, as the page itself says.

use ever_pinler_crawler::PageSource;
use ever_pinler_page_text::{ContactKind, contact_points, plain_text, published, visible_text};
use ever_pinler_text_rules::characters::trim;
use time::format_description::well_known::Iso8601;
use time::{Date, OffsetDateTime, PrimitiveDateTime};

/// The longest name of a writer.
const LONGEST_NAME: usize = 200;
/// The year of the oldest pages of the web that still stand. A page that names an earlier day names no day of its own.
const FIRST_YEAR: i32 = 1995;

/// What a page says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageText {
    pub(crate) text: String,
    pub(crate) published_at: Option<OffsetDateTime>,
    pub(crate) author: Option<String>,
}

/// How the reading of a page ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reading {
    Read(PageText),
    /// The site says that the page is not there any more.
    Gone,
    /// No answer, an error, a file that is no page, another site, or a site that asks not to be read.
    Failed,
}

/// Reads a page that came back from an address, at a moment.
pub(crate) fn page_text(page: &PageSource, address: &str, now: OffsetDateTime) -> PageText {
    if !page.is_html {
        return PageText {
            text: printed(&plain_text(&page.text)),
            published_at: None,
            author: None,
        };
    }
    let html = page.text.as_str();
    let points = contact_points(html, address).into_iter();
    let author = points
        .filter(|point| point.kind == ContactKind::Author)
        .map(|point| trim(&printed(&point.value)).to_owned())
        .find(|name| !name.is_empty() && name.chars().count() <= LONGEST_NAME);
    let published_at = published(html).as_deref().and_then(moment);
    PageText {
        text: printed(&visible_text(html)),
        published_at: published_at.filter(|at| at.year() >= FIRST_YEAR && *at <= now),
        author,
    }
}

/// The text without the signs that stand for nothing a reader sees. The table takes no text with a zero in it.
fn printed(text: &str) -> String {
    let seen = |sign: &char| *sign == '\n' || !sign.is_control();
    text.chars().filter(seen).collect()
}

/// A time as pages write it: with its offset, without one, or a day alone. Without an offset it is read as UTC.
fn moment(written: &str) -> Option<OffsetDateTime> {
    let written = trim(written);
    OffsetDateTime::parse(written, &Iso8601::DEFAULT)
        .or_else(|_| {
            PrimitiveDateTime::parse(written, &Iso8601::DEFAULT).map(PrimitiveDateTime::assume_utc)
        })
        .or_else(|_| Date::parse(written, &Iso8601::DEFAULT).map(|day| day.midnight().assume_utc()))
        .ok()
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const ADDRESS: &str = "https://reviews.example.com/salon-apps";
    const NOW: OffsetDateTime = datetime!(2026-12-24 12:00 UTC);

    fn read(html: &str) -> PageText {
        let page = PageSource {
            text: html.to_owned(),
            is_html: true,
        };
        page_text(&page, ADDRESS, NOW)
    }

    #[test]
    fn a_page_gives_its_text_its_day_and_its_writer() {
        let page = r#"<html><head><meta property="article:published_time" content="2026-02-10T09:30:00+01:00"></head>
            <body><nav>Menu</nav><article><h1>Salon apps</h1><p class="byline">By <a rel="author">Ana Wells</a></p>
            <p>Acme Booking leads the list.</p></article></body></html>"#;
        let read = read(page);
        assert!(
            read.text.contains("Acme Booking leads the list."),
            "{read:?}"
        );
        assert!(!read.text.contains("Menu"), "{read:?}");
        assert_eq!(read.published_at, Some(datetime!(2026-02-10 08:30 UTC)));
        assert_eq!(read.author.as_deref(), Some("Ana Wells"));
    }

    #[test]
    fn a_day_is_read_with_and_without_its_time() {
        let day = datetime!(2026-02-10 00:00 UTC);
        assert_eq!(moment("2026-02-10"), Some(day));
        assert_eq!(moment(" 2026-02-10T00:00:00 "), Some(day));
        assert_eq!(moment("2026-02-10T00:00:00Z"), Some(day));
        assert_eq!(moment("last Tuesday"), None);
    }

    #[test]
    fn a_day_to_come_or_from_before_the_web_is_no_day() {
        let published = |written: &str| {
            let head = r#"<meta property="article:published_time" content="WRITTEN">"#;
            read(&head.replace("WRITTEN", written)).published_at
        };
        assert_eq!(published("2026-12-24T12:00:00Z"), Some(NOW));
        assert_eq!(
            published("1995-01-01"),
            Some(datetime!(1995-01-01 00:00 UTC))
        );
        for wrong in [
            "2026-12-24T12:00:01Z",
            "2099-01-01",
            "1994-12-31",
            "1970-01-01",
            "0001-01-01",
        ] {
            assert_eq!(published(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_page_that_says_nothing_of_itself_has_its_text_alone() {
        let expected = PageText {
            text: "Plain.".to_owned(),
            published_at: None,
            author: None,
        };
        assert_eq!(read("<p>Plain.</p>"), expected);
    }

    #[test]
    fn plain_text_is_kept_as_it_stands() {
        let page = PageSource {
            text: "# Salon apps\r\n\r\n<b>Acme</b> leads.\u{0}".to_owned(),
            is_html: false,
        };
        let expected = PageText {
            text: "# Salon apps\n\n<b>Acme</b> leads.".to_owned(),
            published_at: None,
            author: None,
        };
        assert_eq!(page_text(&page, ADDRESS, NOW), expected);
    }

    #[test]
    fn signs_nobody_sees_are_left_out() {
        let page = r#"<script type="application/ld+json">{"@type": "Article", "author": "Ana\u0000 \u001b[31mWells"}</script>
            <p>Acme&#8;Booking</p>"#;
        let read = read(page);
        assert_eq!(read.author.as_deref(), Some("Ana [31mWells"));
        assert_eq!(read.text, "AcmeBooking");
    }
}
