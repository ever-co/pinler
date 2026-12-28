// SPDX-License-Identifier: Apache-2.0
//! The rows of the gateways. A row without an id or without a name says nothing a person could check. `place` is where a
//! row stands on its page.

use ever_pinler_host_rules::belongs_to_site;
use ever_pinler_research_provider_api::{Observation, Observed};
use ever_pinler_supplier_evidence::values::{number, text};
use ever_pinler_supplier_evidence::{Details, observation, safe_link};
use ever_pinler_text_rules::characters::{is_space, trim};
use serde_json::{Map, Value};
use url::Url;

fn named<'a>(row: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    Some(text(row.get(name))).filter(|text| !text.is_empty())
}

/// A business. `site` is the host of the project.
pub(crate) fn business(row: &Map<String, Value>, place: u64, site: &str) -> Option<Observation> {
    let (id, name) = (named(row, "place_id")?, named(row, "name")?);
    let url = website(text(row.get("website")));
    let host = url.as_ref().map(|url| url.host_str().unwrap_or_default());
    let is_own = host.map(|host| belongs_to_site(host, site));
    let details = Details::new()
        .with("placeId", id)
        .with("reviewCount", number(row.get("reviews")))
        .with("latitude", number(row.get("lat")))
        .with("longitude", number(row.get("lng")))
        .with("openNow", row.get("open_now").and_then(Value::as_bool))
        .with("projectWebsite", is_own)
        .with("resultOrder", place);
    Some(Observation {
        value: number(row.get("rating")).map(Observed::Number),
        url: url.map(String::from),
        ..observation("local-listing", name, details)
    })
}

/// A discussion in a forum.
pub(crate) fn discussion(row: &Map<String, Value>, place: u64) -> Option<Observation> {
    let (id, title) = (named(row, "id")?, named(row, "title")?);
    let details = Details::new()
        .with("postId", id)
        .with("forum", named(row, "forum"))
        .with("comments", number(row.get("num_comments")))
        .with("createdUtc", number(row.get("created_utc")))
        .with("resultOrder", place);
    Some(Observation {
        value: number(row.get("score")).map(Observed::Number),
        ..observation("forum-discussion", title, details)
    })
}

/// The website of a business. Many write it without `https://`.
fn website(written: &str) -> Option<Url> {
    let written = trim(written);
    let start = written.split_once("://").map(|(scheme, _)| scheme);
    let is_whole = start.is_some_and(|scheme| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    });
    if is_whole {
        return safe_link(Some(&written.into()));
    }
    let (host, path) = written.split_once('/').unwrap_or((written, ""));
    let (name, end) = host.rsplit_once('.')?;
    let is_name = |character: char| character.is_ascii_alphanumeric() || "_.-".contains(character);
    let is_host = !name.is_empty()
        && name.chars().all(is_name)
        && end.len() >= 2
        && end.chars().all(|character| character.is_ascii_alphabetic());
    (is_host && !path.contains(is_space))
        .then(|| safe_link(Some(&format!("https://{written}").into())))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_website_may_lack_its_scheme() {
        for (written, address) in [
            (" store.example.org ", "https://store.example.org/"),
            ("store.example.org/a?b=c", "https://store.example.org/a?b=c"),
            ("HTTP://store.example.org", "http://store.example.org/"),
        ] {
            assert_eq!(website(written).map(String::from).as_deref(), Some(address));
        }
        for written in [
            "",
            "store",
            ".org",
            "store.example.org:8080",
            "store.example.org/a b",
            "store.example.1",
            "a store.example.org",
            "https://user@store.example.org",
            "ftp://store.example.org",
            "javascript:alert(1)//store.example.org",
        ] {
            assert_eq!(website(written), None, "{written}");
        }
    }
}
