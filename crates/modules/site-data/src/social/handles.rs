// SPDX-License-Identifier: Apache-2.0
//! Public account identities. Provider calls always use the validated slug, never an address from a page.
use std::collections::BTreeSet;

use ever_pinler_social_source_api::Network;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

fn platform(host: &str) -> Option<Network> {
    let host = host.strip_prefix("www.").unwrap_or(host);
    match host {
        "x.com" | "twitter.com" | "mobile.twitter.com" => Some(Network::X),
        "instagram.com" => Some(Network::Instagram),
        "youtube.com" | "m.youtube.com" => Some(Network::Youtube),
        "tiktok.com" => Some(Network::Tiktok),
        "linkedin.com" => Some(Network::Linkedin),
        "facebook.com" | "m.facebook.com" => Some(Network::Facebook),
        _ => None,
    }
}

fn slug(n: Network, raw: &str) -> Option<String> {
    let (prefix, id) = match n {
        Network::Linkedin if raw.starts_with("in/") => ("in/", &raw[3..]),
        Network::Linkedin => ("", raw.strip_prefix("company/").unwrap_or(raw)),
        Network::Youtube => ("", raw.strip_prefix("channel/").unwrap_or(raw)),
        _ => ("", raw),
    };
    let id = id.strip_prefix('@').unwrap_or(id);
    let valid = |b: u8| {
        b.is_ascii_alphanumeric() || b == b'_' || (n != Network::X && (b == b'.' || b == b'-'))
    };
    if id.is_empty()
        || prefix.len() + id.len() > 128
        || !id.bytes().all(valid)
        || id.starts_with('.')
        || id.ends_with('.')
        || id.contains("..")
        || (n == Network::X && id.len() > 15)
    {
        return None;
    }
    if n == Network::Youtube && Network::is_channel(id) {
        return Some(id.to_owned());
    }
    Some(format!("{prefix}{}", id.to_ascii_lowercase()))
}

fn account(link: &Url) -> Option<(Network, String)> {
    if !matches!(link.scheme(), "http" | "https")
        || !link.username().is_empty()
        || link.password().is_some()
        || link.port().is_some()
    {
        return None;
    }
    let n = platform(link.host_str()?)?;
    let path = link.path().trim_matches('/');
    let id = match n {
        Network::Linkedin if path.starts_with("company/") || path.starts_with("in/") => {
            path.to_owned()
        }
        Network::Linkedin => return None,
        Network::Youtube
            if path
                .strip_prefix("channel/")
                .is_some_and(Network::is_channel) =>
        {
            path.to_owned()
        }
        Network::Youtube | Network::Tiktok if !path.starts_with('@') => return None,
        Network::Facebook if path.eq_ignore_ascii_case("profile.php") => {
            let (_, value) = link.query_pairs().find(|(k, _)| k == "id")?;
            if !value.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            value.into_owned()
        }
        _ => {
            let reserved = [
                "share",
                "share.php",
                "sharer",
                "sharer.php",
                "intent",
                "login",
                "search",
                "home",
                "i",
                "explore",
                "p",
                "reel",
                "reels",
                "stories",
                "about",
                "privacy",
                "help",
                "watch",
                "groups",
                "hashtag",
                "status",
                "notifications",
                "messages",
                "settings",
                "signup",
                "pages",
                "dialog",
                "events",
                "marketplace",
            ];
            if reserved.contains(&path.to_ascii_lowercase().as_str()) {
                return None;
            }
            path.to_owned()
        }
    };
    Some((n, slug(n, &id)?))
}

fn absolute(raw: &str) -> Option<Url> {
    if raw.starts_with("//") {
        Url::parse(&format!("https:{raw}")).ok()
    } else {
        Url::parse(raw).ok()
    }
}

pub(super) fn parse(n: Network, raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.len() > 2048 || raw.contains('\\') || raw.contains(char::is_whitespace) {
        return None;
    }
    if n == Network::Youtube && raw.starts_with("channel/") && !Network::is_channel(&raw[8..]) {
        return None;
    }
    if raw.contains("://")
        || raw.starts_with("//")
        || raw
            .split_once('/')
            .is_some_and(|(host, _)| host.contains('.'))
    {
        let link = absolute(raw).or_else(|| Url::parse(&format!("https://{raw}")).ok())?;
        let (found, handle) = account(&link)?;
        return (n == found).then_some(handle);
    }
    slug(n, raw)
}

type Accounts = BTreeSet<(Network, String)>;

fn add(out: &mut Accounts, link: &str) {
    if out.len() < 60
        && let Some(item) = absolute(link.trim()).as_ref().and_then(account)
    {
        out.insert(item);
    }
}

fn same_as(value: &Value, out: &mut Accounts) {
    match value {
        Value::Array(values) => {
            for v in values {
                same_as(v, out);
            }
        }
        Value::Object(object) => {
            for (key, v) in object {
                if key == "sameAs" {
                    if let Some(one) = v.as_str() {
                        add(out, one);
                    }
                    if let Some(list) = v.as_array() {
                        for one in list.iter().filter_map(Value::as_str) {
                            add(out, one);
                        }
                    }
                } else if key == "@graph" {
                    same_as(v, out);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn discover(body: &str) -> Accounts {
    let mut out = Accounts::new();
    let page = Html::parse_document(body);
    let Ok(items) = Selector::parse(
        r#"a[href],link[rel="me"],meta[name="twitter:site"],meta[property="twitter:site"],script[type="application/ld+json"]"#,
    ) else {
        return out;
    };
    for element in page.select(&items) {
        if out.len() >= 60 {
            break;
        }
        match element.value().name() {
            "script" => {
                if let Ok(value) = serde_json::from_str::<Value>(&element.inner_html()) {
                    same_as(&value, &mut out);
                }
            }
            "meta" => {
                if let Some(id) = element.attr("content").and_then(|v| parse(Network::X, v)) {
                    out.insert((Network::X, id));
                }
            }
            _ => {
                if let Some(href) = element.attr("href") {
                    add(&mut out, href);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_a_profile_from_a_post_or_lookalike() {
        for (n, raw, expected) in [
            (Network::X, "https://twitter.com/Example?ref=1", "example"),
            (Network::Instagram, " @Example.test ", "example.test"),
            (Network::Linkedin, "linkedin.com/in/Example", "in/example"),
            (Network::Linkedin, "company/Example", "example"),
            (
                Network::Facebook,
                "https://m.facebook.com/profile.php?id=312",
                "312",
            ),
            (
                Network::Youtube,
                "https://youtube.com/channel/UCabcDEFGHIJKLMN01234567",
                "UCabcDEFGHIJKLMN01234567",
            ),
            (Network::Tiktok, "//www.tiktok.com/@Example", "example"),
        ] {
            assert_eq!(parse(n, raw).as_deref(), Some(expected));
        }
        for bad in [
            "https://x.com.evil.test/example",
            "https://x.com/intent/tweet",
            "https://x.com/Example/status/34",
            "x.com/home",
            "https://facebook.com/example",
            "@",
            "@a b",
            "a/b",
            "a?b",
            "x.com/%2f",
        ] {
            assert_eq!(parse(Network::X, bad), None, "{bad}");
        }
    }
    #[test]
    fn discovery_combines_markup_and_metadata_once() {
        let html = r#"<a href="https://x.com/example">Follow</a><meta name="twitter:site" content="@Example">
            <a href="https://facebook.com/sharer.php?u=example"></a>
            <script type="application/ld+json">{"@graph":[{"sameAs":["https://linkedin.com/company/example","//instagram.com/example"]}]}</script>"#;
        assert_eq!(discover(html).len(), 3);
    }
}
