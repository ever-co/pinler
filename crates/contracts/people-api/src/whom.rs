// SPDX-License-Identifier: Apache-2.0
//! How somebody is named who may not have a row yet: by an address, or by a login elsewhere.

use ever_pinler_mail_api::Address;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::address_rules::has_address;
use crate::check::{Wrong, host_name, host_of_link, is_at_or_below};

/// The longest address, in characters.
pub const ADDRESS_LENGTH: usize = 254;

const LOGIN_LENGTH: usize = 100;
const LINK_LENGTH: usize = 500;

/// An address as somebody wrote it. It belongs to a person, so the debug form hides it.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct WrittenAddress(pub String);

/// Why a text is not kept as an address. It never repeats the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoAddress {
    /// It is none a mail server could reach.
    NotOne,
    /// It has letters beyond ASCII before the @, which mail servers do not take everywhere yet.
    OtherLettersBeforeAt,
}

impl std::fmt::Display for NoAddress {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotOne => "must be an e-mail address",
            Self::OtherLettersBeforeAt => {
                "Pinler cannot send to addresses with such letters before the @ yet."
            }
        })
    }
}

impl std::error::Error for NoAddress {}

impl WrittenAddress {
    /// The one form in which an address is kept and compared: without spaces around it, in small letters, and a domain with
    /// other letters written in ASCII. Every address goes through here where it comes in: a page, an import, a form, an
    /// account somewhere else, another program. So one spelling cannot get past a "never again" for another.
    pub fn read(&self) -> Result<Address, NoAddress> {
        let written = Address::parse(self.0.trim()).map_err(|_| NoAddress::NotOne)?;
        let (name, domain) = written.as_str().split_once('@').ok_or(NoAddress::NotOne)?;
        let domain = host_name(domain).ok_or(NoAddress::NotOne)?;
        if !name.is_ascii() {
            return Err(NoAddress::OtherLettersBeforeAt);
        }
        let text = format!("{}@{domain}", name.to_ascii_lowercase());
        if text.len() > ADDRESS_LENGTH {
            return Err(NoAddress::NotOne);
        }
        Address::parse(&text).map_err(|_| NoAddress::NotOne)
    }

    pub(crate) fn check(&self, path: &str, wrong: &mut Wrong) -> Option<Address> {
        let read = self.read();
        if let Err(error) = &read {
            wrong.add(path, error.to_string());
        }
        read.ok()
    }
}

impl std::fmt::Debug for WrittenAddress {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("WrittenAddress(hidden)")
    }
}

impl From<&str> for WrittenAddress {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

/// Somebody at a place where people have a login, with no address known.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Elsewhere {
    /// The host, such as `github.com`.
    pub host: String,
    /// The name they have there.
    pub login: String,
    /// The page about them there.
    pub link: String,
}

impl Elsewhere {
    /// Whether both name the same person: the same login at the same host, however it is written.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        self.host.eq_ignore_ascii_case(&other.host)
            && self.login.to_lowercase() == other.login.to_lowercase()
    }

    fn check(&self, wrong: &mut Wrong) -> Self {
        let host = host_name(&self.host);
        let login = self.login.trim();
        let link = self.link.trim();
        if host.is_none() {
            wrong.add("whom.host", "must be the name of a site");
        }
        if login.is_empty() || login.contains('@') || login.chars().any(char::is_whitespace) {
            wrong.add("whom.login", "must be the name this person has there");
        }
        wrong.length("whom.login", login, LOGIN_LENGTH);
        wrong.length("whom.link", link, LINK_LENGTH);
        let of_link = host_of_link(link).filter(|_| link.starts_with("https://"));
        let leads_there = match (&host, &of_link) {
            (Some(host), Some(of_link)) => is_at_or_below(of_link, host),
            _ => false,
        };
        if !leads_there || has_address(link) {
            wrong.add("whom.link", "must be the https address of their page there");
        }
        Self {
            host: host.unwrap_or_default(),
            login: login.to_owned(),
            link: link.to_owned(),
        }
    }
}

/// Whom a caller means.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Whom {
    /// The person with this address.
    Address(WrittenAddress),
    /// The person with this login at this host.
    Elsewhere(Elsewhere),
}

/// The same after the check, in the form that is kept.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Known {
    /// The person with this address.
    Address(Address),
    /// The person with this login at this host.
    Elsewhere(Elsewhere),
}

impl Whom {
    /// Nothing when the address is none. Everything wrong is noted.
    pub(crate) fn check(&self, wrong: &mut Wrong) -> Option<Known> {
        match self {
            Self::Address(written) => written.check("whom.address", wrong).map(Known::Address),
            Self::Elsewhere(person) => Some(Known::Elsewhere(person.check(wrong))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong_of(whom: &Whom) -> Vec<String> {
        let mut wrong = Wrong::default();
        whom.check(&mut wrong);
        let problem = wrong.or(()).err();
        let errors = problem.map_or_else(Vec::new, |problem| problem.errors);
        let lines = errors
            .iter()
            .map(|one| format!("{}: {}", one.path, one.message));
        lines.collect()
    }

    #[test]
    fn an_address_is_kept_in_small_letters_without_spaces() {
        let read = WrittenAddress::from("  Ines.Marti@Example.COM ").read();
        assert_eq!(read.expect("an address").as_str(), "ines.marti@example.com");
        let edge = format!("{}@example.com", "a".repeat(ADDRESS_LENGTH - 12));
        assert!(WrittenAddress(edge.clone()).read().is_ok());
        for wrong in [
            "",
            "ines",
            "ines@localhost",
            "ines@192.0.2.1",
            "ines@ex%61mple.com",
            "a b@example.com",
            &format!("a{edge}"),
        ] {
            let read = WrittenAddress::from(wrong).read();
            assert_eq!(read, Err(NoAddress::NotOne), "{wrong:?}");
        }
        let hidden = format!("{:?}", Whom::Address("ines@example.com".into()));
        assert!(!hidden.contains("ines"), "{hidden}");
    }

    #[test]
    fn an_address_with_other_letters_is_kept_in_ascii_or_not_at_all() {
        let form = "info@xn--mnchen-3ya.example";
        for written in [
            "info@m\u{fc}nchen.example",
            "Info@M\u{dc}NCHEN.example",
            "info@mu\u{308}nchen.example",
            form,
        ] {
            let read = WrittenAddress::from(written).read();
            assert_eq!(read.expect("an address").as_str(), form, "{written}");
        }
        let before = WrittenAddress::from("m\u{fc}ller@example.com");
        assert_eq!(before.read(), Err(NoAddress::OtherLettersBeforeAt));
        let sentence =
            "whom.address: Pinler cannot send to addresses with such letters before the @ yet.";
        assert_eq!(wrong_of(&Whom::Address(before)), [sentence]);
    }

    #[test]
    fn a_login_needs_its_host_and_its_page_there() {
        let ada = Elsewhere {
            host: "Code.Example.com".to_owned(),
            login: " AdaTest ".to_owned(),
            link: "https://code.example.com/adatest".to_owned(),
        };
        assert_eq!(wrong_of(&Whom::Elsewhere(ada.clone())), [] as [String; 0]);
        let same = Elsewhere {
            host: "code.example.com".to_owned(),
            login: "adatest".to_owned(),
            link: String::new(),
        };
        assert!(
            Elsewhere {
                login: "AdaTest".to_owned(),
                ..ada.clone()
            }
            .is_same(&same)
        );
        let link = "whom.link: must be the https address of their page there";
        let login = "whom.login: must be the name this person has there";
        let host = "whom.host: must be the name of a site";
        let cases = [
            (
                Elsewhere {
                    login: "ada@example.com".to_owned(),
                    ..ada.clone()
                },
                vec![login],
            ),
            (
                Elsewhere {
                    login: " ".to_owned(),
                    ..ada.clone()
                },
                vec![login],
            ),
            (
                Elsewhere {
                    link: "https://example.test/ada".to_owned(),
                    ..ada.clone()
                },
                vec![link],
            ),
            (
                Elsewhere {
                    link: "http://code.example.com/ada".to_owned(),
                    ..ada.clone()
                },
                vec![link],
            ),
            (
                Elsewhere {
                    link: "https://code.example.com/ada@example.com".to_owned(),
                    ..ada.clone()
                },
                vec![link],
            ),
            (
                Elsewhere {
                    host: "code".to_owned(),
                    ..ada
                },
                vec![host, link],
            ),
        ];
        for (person, expected) in cases {
            assert_eq!(wrong_of(&Whom::Elsewhere(person)), expected);
        }
    }
}
