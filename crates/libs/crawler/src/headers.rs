// SPDX-License-Identifier: Apache-2.0
//! What the headers of an answer say about its page.

use ever_pinler_audit_rule_api::{Alternate, Canonical, RobotsMark, WrittenIn};
use url::Url;

use crate::address;

/// Words that carry a value after a colon, so what stands in front is no crawler.
const WITH_VALUE: [&str; 4] = [
    "max-snippet",
    "max-image-preview",
    "max-video-preview",
    "unavailable_after",
];
/// More marks than this say nothing new.
const MOST_WORDS: usize = 32;

/// Reads one `X-Robots-Tag`. It may begin with the name of the crawler it speaks to.
pub(crate) fn robots_mark(value: &str) -> Option<RobotsMark> {
    let named = value.split_once(':').filter(|(name, _)| {
        let name = name.trim().to_ascii_lowercase();
        !name.contains([',', ' ']) && !WITH_VALUE.contains(&name.as_str())
    });
    let (crawler, words) = named.unwrap_or(("robots", value));
    mark(crawler, words, WrittenIn::Header)
}

/// A mark for search engines from its words, or nothing when it has none.
pub(crate) fn mark(crawler: &str, words: &str, written_in: WrittenIn) -> Option<RobotsMark> {
    let words = words
        .split(',')
        .map(|word| word.trim().to_ascii_lowercase());
    let words: Vec<String> = words
        .filter(|word| !word.is_empty())
        .take(MOST_WORDS)
        .collect();
    let mark = RobotsMark {
        crawler: crawler.trim().to_ascii_lowercase(),
        words,
        written_in,
    };
    (!mark.words.is_empty()).then_some(mark)
}

/// What one `Link` header says.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Links {
    pub(crate) canonicals: Vec<Canonical>,
    pub(crate) alternates: Vec<Alternate>,
}

/// Reads a `Link` header: `<address>; rel="canonical", <address>; rel="alternate"; hreflang="de"`.
pub(crate) fn links(value: &str, page: &Url) -> Links {
    let mut found = Links::default();
    let mut rest = value;
    while let Some((_, after)) = rest.split_once('<') {
        let Some((written, after)) = after.split_once('>') else {
            break;
        };
        let (parameters, next) = parameters(after);
        rest = next;
        let of = |name: &str| parameters.iter().find(|(known, _)| known == name);
        let kinds = of("rel").map(|(_, kinds)| kinds.to_ascii_lowercase());
        let kinds = kinds.unwrap_or_default();
        let has_kind = |kind: &str| kinds.split_ascii_whitespace().any(|one| one == kind);
        let written = written.trim().to_owned();
        let address = address::read(&written, page);
        if has_kind("canonical") {
            found.canonicals.push(Canonical {
                written,
                address,
                written_in: WrittenIn::Header,
            });
        } else if let Some((_, language)) = of("hreflang").filter(|_| has_kind("alternate")) {
            found.alternates.push(Alternate {
                language: language.clone(),
                written,
                address,
                written_in: WrittenIn::Header,
            });
        }
    }
    found
}

/// The parameters up to the next comma outside quotes, and what follows it.
fn parameters(text: &str) -> (Vec<(String, String)>, &str) {
    let mut is_quoted = false;
    let end = text.find(|character| {
        is_quoted ^= character == '"';
        character == ',' && !is_quoted
    });
    let (own, rest) = match end {
        Some(end) => (&text[..end], &text[end + 1..]),
        None => (text, ""),
    };
    let pairs = own.split(';').filter_map(|one| one.split_once('='));
    let read = pairs.map(|(name, value)| {
        let value = value.trim().trim_matches('"').to_owned();
        (name.trim().to_ascii_lowercase(), value)
    });
    (read.collect(), rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_may_name_its_crawler() {
        let read = |value| robots_mark(value).map(|mark| (mark.crawler, mark.words.join("|")));
        let said = |crawler: &str, words: &str| Some((crawler.to_owned(), words.to_owned()));
        assert_eq!(
            read("NoIndex, nofollow"),
            said("robots", "noindex|nofollow")
        );
        assert_eq!(read("Googlebot: noindex"), said("googlebot", "noindex"));
        assert_eq!(read("max-snippet: 20"), said("robots", "max-snippet: 20"));
        assert_eq!(
            read("unavailable_after: 25 Jun 2030 15:00:00 PST"),
            said("robots", "unavailable_after: 25 jun 2030 15:00:00 pst")
        );
        assert_eq!(read(" , "), None);
    }

    #[test]
    fn a_header_names_the_canonical_address_and_other_languages() {
        let page = Url::parse("https://example.com/a").expect("an address");
        let value = r#"</style.css>; rel=preload, <https://example.com/b>; rel="canonical"; title="a, b", </de>; rel="alternate"; hreflang="de""#;
        let found = links(value, &page);
        assert_eq!(found.canonicals.len(), 1);
        let canonical = found.canonicals[0].address.as_ref().map(Url::as_str);
        assert_eq!(canonical, Some("https://example.com/b"));
        assert_eq!(found.alternates.len(), 1);
        assert_eq!(found.alternates[0].language, "de");
        assert_eq!(links("<no end; rel=canonical", &page), Links::default());
    }
}
