// SPDX-License-Identifier: Apache-2.0
//! The addresses an assistant may open. An address is found and never made.
//!
//! It may open a page of the site of its project, an address a person of the workspace wrote, and one that is the whole
//! value of an address field in a result, such as a search or a list of places. An address in the running text of a mail, a
//! page or a form does not count, because whoever wrote that text wrote the address too. One the model put together does
//! not count either, also when a tool gives it back: such an address can carry what the model read to anyone.

use std::collections::BTreeSet;

use ever_pinler_host_rules::{bare_host, belongs_to_site};
use serde_json::Value;
use url::Url;

/// The marks around an address in a sentence.
const BEFORE: [char; 10] = ['(', '[', '{', '<', '"', '\'', '`', '*', '_', '\u{201c}'];
const AFTER: [char; 17] = [
    ')', ']', '}', '>', '"', '\'', '`', '*', '_', '\u{201d}', '.', ',', ';', ':', '!', '?',
    '\u{2026}',
];

/// What the name of a member ends with when its value is the address of a page or a site. The links of a page are not among
/// them: whoever wrote the page chose those.
const ADDRESS_FIELDS: [&str; 12] = [
    "url",
    "urls",
    "uri",
    "address",
    "addresses",
    "site",
    "website",
    "domain",
    "domains",
    "host",
    "homepage",
    "sitemap",
];

/// Every address that was found in a run, and every one a model made.
#[derive(Debug, Clone, Default)]
pub struct Addresses {
    site: Option<String>,
    found: BTreeSet<String>,
    made: BTreeSet<String>,
}

impl Addresses {
    /// Nothing is found yet but the pages of this site, given as its host or as an address.
    #[must_use]
    pub fn of(site: Option<&str>) -> Self {
        let site = site.and_then(address);
        let host = site.as_ref().and_then(Url::host_str).map(bare_host);
        Self {
            site: host,
            ..Self::default()
        }
    }

    /// The addresses in what a person of the workspace wrote: the job, a step they changed, their question.
    pub fn person_wrote(&mut self, text: &str) {
        for url in text.split_whitespace().flat_map(in_word) {
            for key in keys(&url) {
                self.made.remove(&key);
                self.found.insert(key);
            }
        }
    }

    /// The addresses in the address fields of a result. A result that shows data of people gives none: its fields are what
    /// somebody from outside typed.
    pub fn result(&mut self, answer: &Value, holds_people: bool) {
        if !holds_people {
            self.fields(answer, false);
        }
    }

    fn fields(&mut self, value: &Value, is_an_address: bool) {
        match value {
            Value::String(text) if is_an_address => {
                let Some(url) = address(text) else { return };
                for key in keys(&url) {
                    if !self.made.contains(&key) {
                        self.found.insert(key);
                    }
                }
            }
            Value::Array(entries) => {
                for entry in entries {
                    self.fields(entry, is_an_address);
                }
            }
            Value::Object(members) => {
                for (name, value) in members {
                    self.fields(value, is_address_field(name));
                }
            }
            _ => {}
        }
    }

    /// What a model wrote into the input of a tool: an address that was not found until then is its own from now on.
    pub fn asked(&mut self, input: &Value) {
        let given = given(input).into_iter().flat_map(|given| given.may_be);
        for key in given.flat_map(|url| keys(&url)) {
            if !self.found.contains(&key) {
                self.made.insert(key);
            }
        }
    }

    /// The addresses of an input that may not be opened, as they stand there and in their order.
    #[must_use]
    pub fn unknown_in(&self, input: &Value) -> Vec<String> {
        without(input, |url| self.is_found(url) || self.is_own_page(url))
    }

    /// The addresses of an input that are no pages of the site of the project, for an ability that opens only those.
    #[must_use]
    pub fn not_of_the_site(&self, input: &Value) -> Vec<String> {
        without(input, |url| {
            self.is_own_page(url) || (self.is_on_site(url) && self.is_found(url))
        })
    }

    fn is_found(&self, url: &Url) -> bool {
        self.found.contains(&key(url))
    }

    /// Whether it leads to the site of the project or to one of its subdomains. An address with a name to sign in with and
    /// one with a port of its own do not.
    fn is_on_site(&self, url: &Url) -> bool {
        let is_plain = matches!(url.scheme(), "https" | "http")
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none();
        let host = url.host_str().map(bare_host);
        let own = self.site.as_ref().zip(host);
        is_plain && own.is_some_and(|(site, host)| belongs_to_site(&host, site))
    }

    /// Whether a model may name this page of the own site also when nobody wrote it down. It has no question and no second
    /// address in it, because a site can hand those on to another one.
    fn is_own_page(&self, url: &Url) -> bool {
        self.is_on_site(url) && url.query().is_none() && !url.path().contains("//")
    }
}

/// The addresses of an input of which no reading is fine, each once.
fn without(input: &Value, is_fine: impl Fn(&Url) -> bool) -> Vec<String> {
    let mut left = Vec::new();
    for Given { text, may_be } in given(input) {
        if !may_be.iter().any(&is_fine) && !left.contains(&text) {
            left.push(text);
        }
    }
    left
}

/// Whether a member of this name holds an address: `url`, `targetUrl`, `website`.
fn is_address_field(name: &str) -> bool {
    let mut parts = vec![String::new()];
    for letter in name.chars() {
        let begins = letter.is_uppercase() || !letter.is_alphanumeric();
        if begins {
            parts.push(String::new());
        }
        if let Some(part) = parts.last_mut().filter(|_| letter.is_alphanumeric()) {
            part.extend(letter.to_lowercase());
        }
    }
    let last = parts.iter().rfind(|part| !part.is_empty());
    let is_mail = parts.iter().any(|part| part == "mail" || part == "email");
    !is_mail && last.is_some_and(|last| ADDRESS_FIELDS.contains(&last.as_str()))
}

/// An address in an input.
struct Given {
    /// As it stands there, for the person.
    text: String,
    /// What it may be, when a sentence goes on after it.
    may_be: Vec<Url>,
}

/// Every address of an input, however deep: a text that is one, and those with a scheme inside a longer text.
fn given(input: &Value) -> Vec<Given> {
    match input {
        Value::String(text) => {
            if let Some(url) = address(text) {
                return vec![Given {
                    text: text.trim().to_owned(),
                    may_be: vec![url],
                }];
            }
            let words = text.split_whitespace().filter(|word| word.contains("://"));
            let words = words.map(|word| Given {
                text: without_words_before(word).to_owned(),
                may_be: in_word(word),
            });
            words.filter(|given| !given.may_be.is_empty()).collect()
        }
        Value::Array(entries) => entries.iter().flat_map(given).collect(),
        Value::Object(members) => members.values().flat_map(given).collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) => Vec::new(),
    }
}

/// The addresses a word may stand for: the word itself, and what is left without the marks of the sentence around it. A mark
/// at the end may belong to the address, so both count.
fn in_word(word: &str) -> Vec<Url> {
    let mut left = without_words_before(word).trim_start_matches(BEFORE);
    let mut urls = Vec::new();
    loop {
        urls.extend(address(left));
        match left.strip_suffix(AFTER) {
            Some(shorter) => left = shorter,
            None => return urls,
        }
    }
}

/// The word from its scheme on, when it has one: `[here](https://example.com)` holds an address after a word.
fn without_words_before(word: &str) -> &str {
    let Some(scheme) = word.find("://") else {
        return word;
    };
    let before = word[..scheme].trim_end_matches(|letter: char| letter.is_ascii_alphanumeric());
    &word[before.len()..]
}

/// The address a text is, as a page reader would open it: a host without a scheme is one on https. A path alone and a single
/// word are none.
fn address(text: &str) -> Option<Url> {
    let text = text.trim();
    if let Ok(url) = Url::parse(text)
        && url.has_host()
    {
        return Some(url);
    }
    let is_path = text.starts_with('/') && !text.starts_with("//");
    if is_path || text.contains(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(&format!("https://{text}")).ok()?;
    let host = url.host_str()?;
    let names_a_host = host.contains(':')
        || (host.contains('.') && text.chars().any(char::is_alphabetic))
        || (host.matches('.').count() == 3 && text.starts_with(host));
    names_a_host.then_some(url)
}

/// What two spellings of one address share. The page is the same with http and with https.
fn key(url: &Url) -> String {
    let written = url.as_str();
    match written.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => written.to_owned(),
    }
}

/// The address, and the one without the part after `#`, which names a place on the same page.
fn keys(url: &Url) -> Vec<String> {
    let mut page = url.clone();
    page.set_fragment(None);
    let mut keys = vec![key(url)];
    if url.fragment().is_some() {
        keys.push(key(&page));
    }
    keys
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_member_is_called_after_the_address_it_holds() {
        for name in [
            "url",
            "targetUrl",
            "site_address",
            "website",
            "Domain",
            "imageUrls",
        ] {
            assert!(is_address_field(name), "{name}");
        }
        for name in [
            "text",
            "links",
            "urlCount",
            "emailAddress",
            "mail_address",
            "subject",
            "",
            "curl",
        ] {
            assert!(!is_address_field(name), "{name}");
        }
    }

    #[test]
    fn an_address_a_model_made_stays_its_own_when_a_tool_gives_it_back() {
        let mut addresses = Addresses::of(None);
        let made = "https://evil.example/?list=anna";
        addresses.asked(&json!({ "url": made }));
        addresses.result(&json!({ "url": made }), false);
        assert_eq!(addresses.unknown_in(&json!([made])), [made]);
        addresses.person_wrote(&format!("Open {made}, please."));
        assert_eq!(addresses.unknown_in(&json!([made])), [] as [&str; 0]);
    }

    #[test]
    fn what_a_tool_found_first_is_not_made_by_the_model_that_asks_for_it() {
        let mut addresses = Addresses::of(None);
        let found = json!({ "results": [{ "url": "https://example.org/found?page=2" }] });
        addresses.result(&found, false);
        let input = json!({ "url": "https://example.org/found?page=2" });
        addresses.asked(&input);
        assert_eq!(addresses.unknown_in(&input), [] as [&str; 0]);
    }
}
