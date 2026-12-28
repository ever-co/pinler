// SPDX-License-Identifier: Apache-2.0
//! Which addresses are never kept: those somebody left at a host of source code.
//!
//! People leave an address in a commit to say who wrote it, and the rules of most hosts forbid mail to it. Such an
//! address is refused when somebody asks to write it, and `delivery` asks [`is_given_out`] and [`keeps_no_addresses`]
//! once more before a send. The person can be kept, with a login and no address.
//!
//! The hosts are a data file, `data/hosts-without-addresses.json`, read into the build, so the module, the fake and the
//! second question cannot read different ones. A new plugin that reads repositories adds its host there.

use std::sync::LazyLock;

use ever_pinler_core::problem::Problem;
use ever_pinler_mail_api::Address;
use serde::Deserialize;

use crate::check::{host_name, is_at_or_below};
use crate::refusals::address_not_kept;
use crate::source::Source;

const FILE: &str = include_str!("../data/hosts-without-addresses.json");

/// A host whose addresses are not kept.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostWithoutAddresses {
    /// Its name.
    pub host: String,
    /// Whether every site below it counts as well.
    pub below: bool,
    /// The domains under which it hands out addresses of its own.
    pub gives: Vec<String>,
    /// Why, for a person.
    pub reason: String,
    /// The page the reason was read on.
    pub rules: Option<String>,
    /// The page that names the domains.
    pub documented: Option<String>,
    /// The day both were read.
    pub read: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct HostFile {
    #[serde(rename = "about")]
    _about: String,
    hosts: Vec<HostWithoutAddresses>,
}

static HOSTS: LazyLock<Vec<HostWithoutAddresses>> = LazyLock::new(|| {
    let file: HostFile = serde_json::from_str(FILE).unwrap_or_default();
    file.hosts
});

/// Every host of the file.
#[must_use]
pub fn hosts() -> &'static [HostWithoutAddresses] {
    &HOSTS
}

/// Whether addresses read at this site are not kept.
#[must_use]
pub fn keeps_no_addresses(host: &str) -> bool {
    let Some(host) = host_name(host) else {
        return false;
    };
    hosts().iter().any(|one| {
        let is_below = one.below && is_at_or_below(&host, &one.host);
        is_below || host == one.host
    })
}

/// Whether a host of source code made this address, to stand in for the real one.
#[must_use]
pub fn is_given_out(address: &Address) -> bool {
    let Some(domain) = host_name(address.domain()) else {
        return false;
    };
    let mut given = hosts().iter().flat_map(|one| &one.gives);
    given.any(|upper| is_at_or_below(&domain, upper))
}

/// Whether what this source brought was read at a host of source code. What a person sent themselves was not.
#[must_use]
pub fn is_read_there(source: &Source) -> bool {
    let read = !source.kind.is_from_the_person();
    read && source.hosts().any(|host| keeps_no_addresses(&host))
}

/// Whether this address may be kept, or [`address_not_kept`]. Every method that writes one asks this first.
pub fn may_keep(address: &Address, source: &Source) -> Result<(), Problem> {
    if is_given_out(address) || is_read_there(source) {
        return Err(address_not_kept());
    }
    Ok(())
}

/// Whether these texts may be kept, or [`address_not_kept`] when one of them holds an address read at such a host.
/// Whoever writes a fact, a note or a value asks this first.
pub fn may_keep_texts<'a>(
    texts: impl IntoIterator<Item = &'a str>,
    source: &Source,
) -> Result<(), Problem> {
    if is_read_there(source) && texts.into_iter().any(has_address) {
        return Err(address_not_kept());
    }
    Ok(())
}

/// Whether a mail address stands somewhere in a text.
#[must_use]
pub fn has_address(text: &str) -> bool {
    text.match_indices('@').any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = &text[at + 1..];
        let end = after
            .find(|one: char| !is_of_domain(one))
            .unwrap_or(after.len());
        let domain = after[..end].trim_end_matches(['.', '-']);
        before.is_some_and(is_of_name) && host_name(domain).is_some()
    })
}

fn is_of_name(one: char) -> bool {
    one.is_alphanumeric() || matches!(one, '.' | '_' | '-' | '+' | '\'' | '"' | '~' | '=')
}

fn is_of_domain(one: char) -> bool {
    one.is_alphanumeric() || matches!(one, '.' | '-')
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use time::macros::datetime;

    use super::*;
    use crate::source::{AllowsMail, Basis, SourceKind};

    fn source(kind: SourceKind, place: &str, host: Option<&str>) -> Source {
        Source {
            kind,
            place: place.to_owned(),
            host: host.map(str::to_owned),
            at: datetime!(2026-03-02 09:00 UTC),
            basis: Basis::BusinessContact,
            allows_mail: AllowsMail::Yes,
        }
    }

    fn address(text: &str) -> Address {
        Address::parse(text).expect("an address")
    }

    #[test]
    fn the_file_is_read_and_every_row_says_why_and_since_when() {
        assert!(hosts().len() >= 10, "the hosts are there");
        let names: BTreeSet<&str> = hosts().iter().map(|one| one.host.as_str()).collect();
        assert_eq!(names.len(), hosts().len(), "each host once");
        for one in hosts() {
            assert_eq!(host_name(&one.host).as_ref(), Some(&one.host));
            assert!(one.reason.ends_with('.'), "{}", one.host);
            assert_eq!(one.read.len(), 10, "{}", one.host);
            assert_eq!(
                one.gives.is_empty(),
                one.documented.is_none(),
                "{}",
                one.host
            );
            for domain in &one.gives {
                assert_eq!(host_name(domain).as_ref(), Some(domain));
            }
            for page in [&one.rules, &one.documented].into_iter().flatten() {
                assert!(page.starts_with("https://"), "{page}");
            }
        }
    }

    /// A file that did not read would leave the list empty, and then every address would be let in.
    #[test]
    fn the_hosts_of_source_code_are_in_the_file_by_name() {
        for host in [
            "github.com",
            "gitlab.com",
            "bitbucket.org",
            "codeberg.org",
            "sr.ht",
            "sourceforge.net",
            "gitee.com",
            "huggingface.co",
            "launchpad.net",
            "gitea.com",
        ] {
            assert!(keeps_no_addresses(host), "{host}");
        }
        assert!(!keeps_no_addresses("example.com"));
    }

    #[test]
    fn an_address_read_at_a_host_of_the_file_is_not_kept() {
        let ines = address("ines@example.com");
        for one in hosts() {
            let below = format!("raw.{}", one.host);
            let page = format!("https://{}/ines", one.host);
            let read = [
                source(SourceKind::Page, "", Some(&one.host)),
                source(SourceKind::Tool, "", Some(&below)),
                source(SourceKind::Tool, "", Some(&one.host.to_uppercase())),
                source(SourceKind::Typed, &page, None),
                source(SourceKind::Imported, &page, None),
                source(SourceKind::Synced, "", Some(&one.host)),
            ];
            for source in read {
                assert_eq!(
                    may_keep(&ines, &source),
                    Err(address_not_kept()),
                    "{source:?}"
                );
            }
            for kind in [SourceKind::SignedUp, SourceKind::WroteToUs] {
                assert_eq!(
                    may_keep(&ines, &source(kind, &page, Some(&one.host))),
                    Ok(())
                );
            }
        }
        let elsewhere = source(
            SourceKind::Page,
            "https://example.com/team",
            Some("example.com"),
        );
        assert_eq!(may_keep(&ines, &elsewhere), Ok(()));
    }

    #[test]
    fn an_address_a_host_made_is_never_kept() {
        for domain in hosts().iter().flat_map(|one| &one.gives) {
            for given in [format!("1+ines@{domain}"), format!("ines@a.{domain}")] {
                let signed_up = source(SourceKind::SignedUp, "the form", None);
                assert_eq!(
                    may_keep(&address(&given), &signed_up),
                    Err(address_not_kept())
                );
            }
        }
        assert!(!is_given_out(&address("ines@noreply.example.com")));
    }

    #[test]
    fn an_address_is_found_inside_a_text() {
        for text in [
            "write to ines@example.com.",
            "<ines.marti+x@mail.example.com>",
            "mailto:ines@example.com",
            "Inés@Example.COM",
            "a@b, then ines@example.test",
        ] {
            assert!(has_address(text), "{text}");
        }
        for text in [
            "",
            "@ines",
            "https://example.com/@ines",
            "5 @ 3.20",
            "ines@home",
            "a @example.com",
        ] {
            assert!(!has_address(text), "{text}");
        }
    }

    #[test]
    fn a_text_from_such_a_host_holds_no_address() {
        let there = source(SourceKind::Page, "", Some("github.com"));
        let here = source(SourceKind::Typed, "a call", None);
        let texts = ["Ines", "ask ines@example.com"];
        assert_eq!(may_keep_texts(texts, &there), Err(address_not_kept()));
        assert_eq!(may_keep_texts(texts, &here), Ok(()));
        assert_eq!(may_keep_texts(["Ines", "@ines"], &there), Ok(()));
    }
}
