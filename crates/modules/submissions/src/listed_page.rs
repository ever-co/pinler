// SPDX-License-Identifier: Apache-2.0
//! The public page a listing badge leads to: where the product is listed, written as plain markup so a reader without
//! scripts and a search engine told to keep away read the same thing. It shows only what the badge evidence holds.

use time::OffsetDateTime;
use time::macros::format_description;
use url::Url;

use crate::badge_image::escaped;
use crate::report::EvidenceLine;

/// The sentence after the count of listings.
const RECHECKED: &str = "Pinler reads each listing again to check it is still there.";
/// What a row says of a listing nobody checked yet.
const NOT_YET: &str = "Not yet";
/// A destination the catalog no longer has.
const UNFOLLOWED: &str = "A site Pinler no longer follows";
/// A listing without an address.
const NOT_RECORDED: &str = "Not recorded";
/// A day the entry never got.
const UNKNOWN: &str = "Unknown";
/// The title and the sentence of a badge that is off, never was, or moved.
const OFF_TITLE: &str = "This badge is off";
const OFF_SENTENCE: &str =
    "Its owner turned it off or gave it a new address. Ask them for the current one.";

/// The look of the reports of the app, in the tokens of its light and dark set, so the page needs no file but the
/// wordmark and the mark.
const STYLE: &str = "\
:root{color-scheme:light dark;--bg:#ffffff;--text:#0f172a;--secondary:#475569;--border:#dce2ea;--accent:#2453c7}\
@media (prefers-color-scheme:dark){:root{--bg:#0f1419;--text:#e2e8f0;--secondary:#b0bac8;--border:#334155;--accent:#a8bfff}}\
body{margin:0;background:var(--bg);color:var(--text);\
font:15px/1.55 -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,'Helvetica Neue',Arial,sans-serif}\
main{display:grid;gap:1rem;max-width:72rem;margin-inline:auto;padding:clamp(1rem,4vw,3rem)}\
h1,p{margin:0}\
h1{font-size:clamp(28px,3vw,40px);font-weight:600;line-height:1.17;letter-spacing:-0.035em}\
a{color:var(--accent);text-decoration:none;text-underline-offset:3px}\
a:hover{text-decoration:underline}\
a:focus-visible{outline:2px solid var(--accent);outline-offset:3px}\
.muted,th{color:var(--secondary)}\
.brand{display:inline-flex;align-items:center;gap:8px;color:var(--text)}\
.letters{width:126px;height:22px;background-color:currentColor;mask:url('/brand/pinler.svg') left center/contain no-repeat}\
.table-scroll{overflow:auto}\
table{border-collapse:collapse;width:100%;white-space:nowrap}\
th,td{padding:12px 12px 12px 0;text-align:start;border-bottom:1px solid var(--border)}\
th{font-size:13px;font-weight:550}\
tr:last-child td{border:0}\
.address{min-width:16rem;white-space:normal;overflow-wrap:anywhere}";

/// What the page may load: its own style, the mark and the wordmark of this server, no script and no outside file.
pub(crate) const PAGE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src 'self'; base-uri 'none'; form-action 'none'";

/// What the product and its listings say on the public page.
pub(crate) struct Listings<'a> {
    pub(crate) name: &'a str,
    pub(crate) summary: &'a str,
    pub(crate) listed: u64,
    pub(crate) lines: &'a [EvidenceLine],
}

/// The page of a live badge.
pub(crate) fn listed_page(listings: &Listings<'_>) -> String {
    let title = format!("Where {} is listed", listings.name);
    let summary = escaped(listings.summary);
    let mut body = vec![
        format!("<h1>{}</h1>", escaped(&title)),
        format!("<p>{summary}</p>"),
        format!(
            r#"<p class="muted">{} {RECHECKED}</p>"#,
            listed_on(listings.listed)
        ),
    ];
    if !listings.lines.is_empty() {
        body.push(table(listings.lines));
    }
    document(&title, Some(&summary), &body.concat())
}

/// The page of a badge that is off, was replaced or never existed.
pub(crate) fn badge_off_page() -> String {
    let body = format!("<h1>{OFF_TITLE}</h1><p>{OFF_SENTENCE}</p>");
    document(OFF_TITLE, None, &body)
}

/// On how many sites the product is listed, as the badge says it.
fn listed_on(count: u64) -> String {
    match count {
        0 => "Not listed on any site yet.".to_owned(),
        1 => "Listed on 1 site.".to_owned(),
        _ => format!("Listed on {count} sites."),
    }
}

fn table(lines: &[EvidenceLine]) -> String {
    let rows: String = lines.iter().map(row).collect();
    [
        r#"<div class="table-scroll"><table aria-label="Listings">"#,
        "<thead><tr><th>Site</th><th>Listing</th><th>Listed since</th><th>Last checked</th></tr></thead>",
        "<tbody>",
        &rows,
        "</tbody></table></div>",
    ]
    .concat()
}

fn row(line: &EvidenceLine) -> String {
    let site = escaped(line.destination.as_deref().unwrap_or(UNFOLLOWED));
    let listing = match line.address.as_deref().and_then(web_address) {
        Some(address) => {
            let address = escaped(&address);
            format!(r#"<a href="{address}" rel="nofollow noreferrer">{address}</a>"#)
        }
        None => NOT_RECORDED.to_owned(),
    };
    let since = day(line.listed_since).unwrap_or_else(|| UNKNOWN.to_owned());
    let checked = day(line.last_checked_at).unwrap_or_else(|| NOT_YET.to_owned());
    format!(
        r#"<tr><td>{site}</td><td class="address">{listing}</td><td>{since}</td><td>{checked}</td></tr>"#
    )
}

/// An address a reader may follow: only one on the web, written as a browser writes it.
fn web_address(recorded: &str) -> Option<String> {
    let address = Url::parse(recorded).ok()?;
    let on_the_web = matches!(address.scheme(), "http" | "https");
    on_the_web.then(|| address.to_string())
}

/// A day as the pages of the app write it, such as Dec 18, 2026.
fn day(moment: Option<OffsetDateTime>) -> Option<String> {
    let format = format_description!("[month repr:short] [day padding:none], [year]");
    moment?.format(&format).ok()
}

fn document(title: &str, description: Option<&str>, body: &str) -> String {
    let title = escaped(title);
    let description = description.map_or_else(String::new, |text| {
        format!(r#"<meta name="description" content="{text}">"#)
    });
    [
        r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">"#,
        r#"<meta name="viewport" content="width=device-width, initial-scale=1">"#,
        r#"<meta name="robots" content="noindex, nofollow">"#,
        &format!("<title>{title}</title>"),
        &description,
        &format!("<style>{STYLE}</style>"),
        "</head><body><main>",
        r#"<header><a class="brand" href="https://pinler.com" aria-label="Ever Pinler">"#,
        r#"<img src="/icon.svg" width="30" height="32" alt=""><span class="letters"></span></a></header>"#,
        body,
        "</main></body></html>",
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::{Listings, badge_off_page, day, listed_page, web_address};
    use crate::report::EvidenceLine;

    fn line(destination: Option<&str>, address: Option<&str>) -> EvidenceLine {
        EvidenceLine {
            destination: destination.map(str::to_owned),
            destination_kind: Some("list".to_owned()),
            address: address.map(str::to_owned),
            listed_since: Some(datetime!(2026-12-04 09:00 UTC)),
            last_checked_at: None,
        }
    }

    #[test]
    fn a_reader_finds_where_the_product_is_listed_without_scripts() {
        let lines = [line(
            Some("Awesome Example"),
            Some("https://github.com/example-org/awesome-example/pull/7"),
        )];
        let page = listed_page(&Listings {
            name: "Pg Bridge",
            summary: "Query PostgreSQL from any MCP client.",
            listed: 1,
            lines: &lines,
        });
        assert!(page.contains("<title>Where Pg Bridge is listed</title>"));
        assert!(page.contains("<h1>Where Pg Bridge is listed</h1>"));
        assert!(page.contains(r#"<meta name="robots" content="noindex, nofollow">"#));
        assert!(page.contains(
            "Listed on 1 site. Pinler reads each listing again to check it is still there."
        ));
        assert!(page.contains(r#"<table aria-label="Listings">"#));
        assert!(page.contains(
            r#"<td>Awesome Example</td><td class="address"><a href="https://github.com/example-org/awesome-example/pull/7" rel="nofollow noreferrer">"#
        ));
        assert!(page.contains("<td>Dec 4, 2026</td><td>Not yet</td>"));
        assert!(!page.contains("<script"));
    }

    #[test]
    fn a_product_without_live_listings_says_so_and_shows_no_table() {
        let page = listed_page(&Listings {
            name: "Query Bridge",
            summary: "Query a database from any MCP client.",
            listed: 0,
            lines: &[],
        });
        assert!(page.contains("Not listed on any site yet."));
        assert!(!page.contains("<table"));
        let many = listed_page(&Listings {
            name: "Query Bridge",
            summary: "Query a database from any MCP client.",
            listed: 12,
            lines: &[],
        });
        assert!(many.contains("Listed on 12 sites."));
    }

    #[test]
    fn a_listing_says_what_the_catalog_and_the_entry_no_longer_hold() {
        let lines = [
            line(None, None),
            line(Some("Dev Picks"), Some("javascript:alert(1)")),
        ];
        let page = listed_page(&Listings {
            name: "Pg Bridge",
            summary: "Query PostgreSQL.",
            listed: 2,
            lines: &lines,
        });
        assert!(page.contains(
            r#"<td>A site Pinler no longer follows</td><td class="address">Not recorded</td>"#
        ));
        assert!(page.contains(r#"<td>Dev Picks</td><td class="address">Not recorded</td>"#));
        assert!(!page.contains("javascript:"));
    }

    #[test]
    fn a_name_or_summary_cannot_open_markup() {
        let page = listed_page(&Listings {
            name: "<b>Bridge</b>",
            summary: r#"Fast "and" <script>alert(1)</script>"#,
            listed: 0,
            lines: &[],
        });
        assert!(!page.contains("<script>"));
        assert!(!page.contains("<b>"));
        assert!(page.contains("Where &lt;b&gt;Bridge&lt;/b&gt; is listed"));
        assert!(page.contains(r#"content="Fast &quot;and&quot; &lt;script&gt;"#));
    }

    #[test]
    fn a_badge_that_is_off_says_what_to_do() {
        let page = badge_off_page();
        assert!(page.contains("<title>This badge is off</title>"));
        assert!(page.contains(
            "<p>Its owner turned it off or gave it a new address. Ask them for the current one.</p>"
        ));
        assert!(page.contains(r#"content="noindex, nofollow""#));
    }

    #[test]
    fn days_and_addresses_read_as_the_pages_of_the_app_write_them() {
        assert_eq!(
            day(Some(datetime!(2026-12-18 10:00 UTC))).as_deref(),
            Some("Dec 18, 2026")
        );
        assert_eq!(day(None), None);
        assert_eq!(
            web_address("https://example.com/a b").as_deref(),
            Some("https://example.com/a%20b")
        );
        assert_eq!(web_address("ftp://example.com/list"), None);
        assert_eq!(web_address("not an address"), None);
    }
}
