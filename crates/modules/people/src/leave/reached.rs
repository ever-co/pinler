// SPDX-License-Identifier: Apache-2.0
//! The addresses and logins somebody had, looked for in what others typed. An address says more clearly who somebody was
//! than a name does.

use std::collections::BTreeSet;

/// Every address and login of one person, also those of everybody they were merged with.
#[derive(Debug, Default)]
pub(super) struct Reached {
    addresses: BTreeSet<String>,
    logins: BTreeSet<String>,
}

/// Whether the letters of an address or a login go on at this one, seen from its end: `ada@example.com` is no part of
/// `nada@example.com`, and a dot belongs to it only when a letter follows.
fn goes_on(mut near: impl Iterator<Item = char>, joins: &[char]) -> bool {
    match near.next() {
        Some(one) if joins.contains(&one) => near.next().is_some_and(char::is_alphanumeric),
        Some(one) => one.is_alphanumeric() || ['-', '_', '+', '%'].contains(&one),
        None => false,
    }
}

/// Whether a text holds this one as a whole.
fn holds(text: &str, one: &str, joins: &[char]) -> bool {
    text.match_indices(one).any(|(at, _)| {
        let (before, rest) = text.split_at(at);
        let after = rest.strip_prefix(one).unwrap_or_default();
        !goes_on(before.chars().rev(), joins) && !goes_on(after.chars(), joins)
    })
}

impl Reached {
    pub(super) fn add_address(&mut self, address: Option<&str>) {
        self.addresses.extend(address.map(str::to_lowercase));
    }

    pub(super) fn add_login(&mut self, login: Option<&str>) {
        self.logins.extend(login.map(str::to_lowercase));
    }

    /// Whether a text is one of them and nothing else. A login can have the sign in front that people write there.
    pub(super) fn is(&self, text: &str) -> bool {
        let text = text.trim().to_lowercase();
        let login = text.strip_prefix('@').unwrap_or(&text);
        self.addresses.contains(&text) || self.logins.contains(login)
    }

    /// Whether a text holds one of them as a whole.
    pub(super) fn is_in(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let has_address = self.addresses.iter().any(|one| holds(&text, one, &['.']));
        // `ada` is not in `ada@example.com`: that is the address of somebody.
        let has_login = || self.logins.iter().any(|one| holds(&text, one, &['.', '@']));
        has_address || has_login()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.addresses.is_empty() && self.logins.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ada() -> Reached {
        let mut ada = Reached::default();
        ada.add_address(Some("ada@example.com"));
        ada.add_address(None);
        ada.add_login(Some("AdaL"));
        ada
    }

    #[test]
    fn a_text_holds_a_whole_address_or_login_or_none() {
        for text in [
            "Ask ada@example.com",
            "Ask ADA@Example.com.",
            "Ada Lovelace <ada@example.com>, at the fair",
            "mailto:ada@example.com",
            "ada@example.com",
            "see @adal",
            "https://code.example/adal/engine",
            "AdaL. She wrote it",
            "adal: yes",
        ] {
            assert!(ada().is_in(text), "{text}");
        }
        for text in [
            "nada@example.com",
            "x.ada@example.com",
            "tom+ada@example.com",
            "ada@example.com.au",
            "ada@example.community",
            "ada@example.org",
            "adal@example.org",
            "tom@adal",
            "adal-boats",
            "the-adal",
            "adal.example",
            "adalbert",
            "Ada",
            "",
        ] {
            assert!(!ada().is_in(text), "{text}");
        }
        assert!(!Reached::default().is_in("ada@example.com"));
    }

    #[test]
    fn a_text_is_one_of_them_or_more_than_that() {
        for text in ["ada@example.com", " ADA@example.com ", "adal", "@AdaL"] {
            assert!(ada().is(text), "{text}");
        }
        for text in [
            "Ask ada@example.com",
            "nada@example.com",
            "@ada@example.com",
            "adal2",
            "",
        ] {
            assert!(!ada().is(text), "{text}");
        }
        assert!(Reached::default().is_empty());
        assert!(!ada().is_empty());
    }
}
