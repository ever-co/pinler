// SPDX-License-Identifier: Apache-2.0
//! What a person gives for a brand or a competitor, checked and put in the form the tables keep.
//!
//! A website is a domain or an address with a path: the host is what answers are matched on, the path only narrows the
//! research of the set-up. Names are compared by their keys, so two ways to write one name stand once.

use std::collections::BTreeSet;

use ever_pinler_answer_text::keys::name_key;
use ever_pinler_host_rules::{bare_host, is_public_host};
use url::Url;

/// The most other names a company has beside its name.
pub(crate) const MOST_OTHER_NAMES: usize = 50;

/// The most competitors a project tracks.
pub(crate) const MOST_COMPETITORS: usize = 500;

/// The most domains and accounts of one company.
pub(crate) const MOST_DOMAINS: usize = 50;

/// The longest name.
const LONGEST_NAME: usize = 160;

/// The longest path of a website.
const LONGEST_PATH: usize = 512;

/// The longest path of an account.
const LONGEST_ACCOUNT: usize = 200;

pub(crate) const WRONG_WEBSITE: &str =
    "Enter a domain such as example.com, or an address with a path.";
pub(crate) const WRONG_NAME: &str = "A name has 1 to 160 characters.";
pub(crate) const TOO_MANY_NAMES: &str = "A company has at most 50 other names.";
pub(crate) const TOO_MANY_DOMAINS: &str = "A company has at most 50 domains and accounts.";
pub(crate) const TOO_MANY_COMPETITORS: &str = "A project tracks at most 500 competitors.";

/// A site as the tables keep it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Website {
    /// In small letters, without `www.`.
    pub(crate) host: String,
    /// The part of the site the brand is, without a closing slash.
    pub(crate) path: Option<String>,
}

/// The site a person wrote, as a domain or a whole address.
pub(crate) fn website(written: &str) -> Result<Website, &'static str> {
    let written = written.trim();
    let address = if written.contains("://") {
        written.to_owned()
    } else {
        format!("https://{written}")
    };
    let url = Url::parse(&address).map_err(|_| WRONG_WEBSITE)?;
    let web = matches!(url.scheme(), "http" | "https");
    let host = url
        .host_str()
        .map(bare_host)
        .filter(|host| web && is_public_host(host));
    let host = host.ok_or(WRONG_WEBSITE)?;
    let path = url.path().trim_end_matches('/');
    let fits = path.len() <= LONGEST_PATH && !path.contains(char::is_whitespace);
    if !fits {
        return Err(WRONG_WEBSITE);
    }
    let path = (!path.is_empty()).then(|| path.to_owned());
    Ok(Website { host, path })
}

/// A domain or an account of a company: the host, and for an account its path.
pub(crate) fn domain(written: &str) -> Result<String, &'static str> {
    let site = website(written)?;
    let path = site.path.unwrap_or_default();
    if path.len() > LONGEST_ACCOUNT {
        return Err(WRONG_WEBSITE);
    }
    Ok(site.host + &path)
}

/// A name with its key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Name {
    pub(crate) name: String,
    pub(crate) key: String,
}

/// The names of a company: its own first, then the others as written, each key once. A name without a letter or a number
/// has no key and is refused.
pub(crate) fn names(name: &str, others: &[String]) -> Result<Vec<Name>, &'static str> {
    if others.len() > MOST_OTHER_NAMES {
        return Err(TOO_MANY_NAMES);
    }
    let mut seen = BTreeSet::new();
    let mut kept = Vec::new();
    for written in std::iter::once(name).chain(others.iter().map(String::as_str)) {
        let written = written.trim();
        let key = name_key(written);
        let fits = (1..=LONGEST_NAME).contains(&written.chars().count()) && !key.is_empty();
        if !fits {
            return Err(WRONG_NAME);
        }
        if seen.insert(key.clone()) {
            kept.push(Name {
                name: written.to_owned(),
                key,
            });
        }
    }
    Ok(kept)
}

/// The domains of a company, each once, in the order given.
pub(crate) fn domains(written: &[String]) -> Result<Vec<String>, &'static str> {
    if written.len() > MOST_DOMAINS {
        return Err(TOO_MANY_DOMAINS);
    }
    let mut seen = BTreeSet::new();
    let mut kept = Vec::new();
    for one in written {
        let domain = domain(one)?;
        if seen.insert(domain.clone()) {
            kept.push(domain);
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_website_is_a_domain_or_an_address_with_a_path() {
        let site = |host: &str, path: Option<&str>| {
            Ok(Website {
                host: host.to_owned(),
                path: path.map(str::to_owned),
            })
        };
        let cases = [
            ("example.com", site("example.com", None)),
            ("  Example.COM/ ", site("example.com", None)),
            ("www.example.com", site("example.com", None)),
            ("https://shop.example.com", site("shop.example.com", None)),
            ("example.com/shoes", site("example.com", Some("/shoes"))),
            (
                "http://www.example.com/shoes/",
                site("example.com", Some("/shoes")),
            ),
            (
                "example.com/shoes?page=2#top",
                site("example.com", Some("/shoes")),
            ),
            ("localhost", Err(WRONG_WEBSITE)),
            ("ftp://example.com", Err(WRONG_WEBSITE)),
            ("not a site", Err(WRONG_WEBSITE)),
            ("", Err(WRONG_WEBSITE)),
        ];
        for (written, expected) in cases {
            assert_eq!(website(written), expected, "{written:?}");
        }
    }

    #[test]
    fn an_account_keeps_its_path_and_a_site_its_host() {
        assert_eq!(
            domain("https://www.linkedin.example.com/company/acme/"),
            Ok("linkedin.example.com/company/acme".to_owned())
        );
        assert_eq!(
            domain("Acme.example.com"),
            Ok("acme.example.com".to_owned())
        );
        let twice = [
            "acme.example.com".to_owned(),
            "www.acme.example.com".to_owned(),
        ];
        assert_eq!(domains(&twice), Ok(vec!["acme.example.com".to_owned()]));
        let many = vec!["acme.example.com".to_owned(); MOST_DOMAINS + 1];
        assert_eq!(domains(&many), Err(TOO_MANY_DOMAINS));
    }

    #[test]
    fn a_name_stands_once_whatever_its_writing() {
        let others = [
            "ACME booking".to_owned(),
            "Acmé".to_owned(),
            "Acme".to_owned(),
        ];
        let kept = names("Acme Booking", &others).expect("names");
        let keys: Vec<_> = kept.iter().map(|name| name.key.as_str()).collect();
        assert_eq!(keys, ["acme booking", "acme"]);
        assert_eq!(kept[1].name, "Acmé", "the first writing stays");
        assert_eq!(names("&&", &[]), Err(WRONG_NAME));
        assert_eq!(names(&"a".repeat(161), &[]), Err(WRONG_NAME));
        let many = vec!["Acme".to_owned(); MOST_OTHER_NAMES + 1];
        assert_eq!(names("Acme", &many), Err(TOO_MANY_NAMES));
    }
}
