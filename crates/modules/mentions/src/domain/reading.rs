// SPDX-License-Identifier: Apache-2.0
//! What the source of a page says of the product and its competitors.
//!
//! The source is read with patterns on purpose, not as a tree: broken markup reads the same, and every stored reading was
//! made this way.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use ever_pinler_host_rules::site::belongs_to_site;
use ever_pinler_text_rules::words::words;
use regex::Regex;
use url::Url;

use super::product::{ProductTerms, without_www};

/// A link of the source, in the three ways of quoting one.
static LINK: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let space = r"[\s\x{FEFF}&&[^\x{85}]]*";
    let unquoted = r"[^\s\x{FEFF}>]+";
    let link = format!(r#"(?-u:\b)(?i-u:href){space}={space}(?:"([^"]*)"|'([^']*)'|({unquoted}))"#);
    Regex::new(&link).ok()
});
static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("<[^>]+>").ok());

/// Elements whose text no reader sees.
const UNSEEN: [&str; 4] = ["script", "style", "noscript", "template"];

/// What a page says. A link counts when it leads to a site or into the repository; a name counts when the text holds it
/// as whole words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct PageFindings {
    pub(crate) links_product: bool,
    pub(crate) mentions_product: bool,
    pub(crate) competitors_linked: Vec<String>,
    pub(crate) competitors_mentioned: Vec<String>,
}

/// Where the links of a page lead: the hosts without `www.`, and the whole addresses in lower case.
struct Links {
    hosts: BTreeSet<String>,
    addresses: Vec<String>,
}

fn links(html: &str, page: &str) -> Links {
    let mut found = Links {
        hosts: BTreeSet::new(),
        addresses: Vec::new(),
    };
    let (Some(pattern), Ok(base)) = (LINK.as_ref(), Url::parse(page)) else {
        return found;
    };
    for link in pattern.captures_iter(html) {
        let written = (1..=3).find_map(|group| link.get(group));
        let written = written.map_or("", |written| written.as_str());
        let Ok(address) = base.join(&written.replace("&amp;", "&")) else {
            continue;
        };
        if !matches!(address.scheme(), "http" | "https") {
            continue;
        }
        let host = without_www(address.host_str().unwrap_or_default());
        found.hosts.insert(host);
        found.addresses.push(address.as_str().to_lowercase());
    }
    found
}

/// The start of the first element of [`UNSEEN`] from a place on, with its name.
fn next_unseen(lower: &str, from: usize) -> Option<(usize, &'static str)> {
    let mut at = from;
    while let Some(offset) = lower[at..].find('<') {
        let start = at + offset;
        let rest = &lower[start + 1..];
        let name = UNSEEN.into_iter().find(|name| {
            let after = rest.strip_prefix(name);
            let inside_word = |after: &str| {
                after.starts_with(|next: char| next.is_ascii_alphanumeric() || next == '_')
            };
            after.is_some_and(|after| !inside_word(after))
        });
        if let Some(name) = name {
            return Some((start, name));
        }
        at = start + 1;
    }
    None
}

/// The end of the element with this name that is open at a place: after the first closing tag.
fn end_of(lower: &str, from: usize, name: &str) -> Option<usize> {
    let closing = format!("</{name}");
    let mut at = from;
    while let Some(offset) = lower[at..].find(&closing) {
        let after = at + offset + closing.len();
        let spaces =
            lower[after..].trim_start_matches(ever_pinler_text_rules::characters::is_space);
        if spaces.starts_with('>') {
            return Some(lower.len() - spaces.len() + 1);
        }
        at = after;
    }
    None
}

/// The source without scripts, styles and templates. One that never ends stays, as a page that was cut off reads.
fn without_code(html: &str) -> Cow<'_, str> {
    let lower = html.to_ascii_lowercase();
    let mut kept = String::new();
    let mut from = 0;
    let mut searched = 0;
    // A page may open one element many times and never close it, so a name without a closing tag is not looked for again.
    let mut unclosed: Vec<&str> = Vec::new();
    while let Some((start, name)) = next_unseen(&lower, searched) {
        searched = start + 1;
        if unclosed.contains(&name) {
            continue;
        }
        let Some(end) = end_of(&lower, start, name) else {
            unclosed.push(name);
            continue;
        };
        kept.push_str(&html[from..start]);
        kept.push(' ');
        from = end;
        searched = end;
    }
    if from == 0 {
        return Cow::Borrowed(html);
    }
    kept.push_str(&html[from..]);
    Cow::Owned(kept)
}

/// The text a reader of the page sees, near enough to look for names in it.
fn text_of(html: &str) -> String {
    let source = without_code(html);
    let text = match TAG.as_ref() {
        Some(tag) => tag.replace_all(&source, " "),
        None => source,
    };
    text.replace("&nbsp;", " ").replace("&amp;", "&")
}

fn is_in_repository(link: &str, repository: &str) -> bool {
    let after = link.strip_prefix(repository);
    after.is_some_and(|after| after.is_empty() || after.starts_with(['/', '?', '#']))
}

/// What the source of a page says of the product and of these competitors.
pub(crate) fn page_findings(
    html: &str,
    page: &str,
    product: &ProductTerms,
    competitors: &[String],
) -> PageFindings {
    let links = links(html, page);
    let text = format!(" {} ", words(&text_of(html)));
    let names = |term: &str| {
        let wanted = words(term);
        !wanted.is_empty() && text.contains(&format!(" {wanted} "))
    };
    let leads_to = |site: &str| links.hosts.iter().any(|host| belongs_to_site(host, site));
    let repository = product.repository.as_deref().map(str::to_lowercase);
    let links_repository = repository.as_deref().is_some_and(|repository| {
        let mut addresses = links.addresses.iter();
        addresses.any(|link| is_in_repository(link, repository))
    });
    let shown_repository = repository
        .as_deref()
        .map(|address| address.strip_prefix("https://").unwrap_or(address));
    let mut terms = product
        .hosts
        .iter()
        .map(String::as_str)
        .chain(product.name.as_deref())
        .chain(shown_repository);
    let those = |is_there: &dyn Fn(&str) -> bool| {
        let found = competitors.iter().filter(|site| is_there(site));
        found.cloned().collect::<Vec<String>>()
    };
    PageFindings {
        links_product: product.hosts.iter().any(|site| leads_to(site)) || links_repository,
        mentions_product: terms.any(names),
        competitors_linked: those(&leads_to),
        competitors_mentioned: those(&names),
    }
}
