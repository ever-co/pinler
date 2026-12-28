// SPDX-License-Identifier: Apache-2.0
//! What is wrong with an input, each member with a sentence.

use ever_pinler_core::problem::{FieldProblem, Problem};
use url::Host;

use crate::refusals::check_details;

/// What is missing when an address was read somewhere and nobody says where.
pub const SITE_NEEDED: &str = "Say which site this address comes from.";

/// What is missing when somebody gets an address and nobody says from where.
pub const SOURCE_NEEDED: &str = "Say how you know this person.";

/// Collects everything that is wrong, so a person reads it at once.
#[derive(Debug, Default)]
pub(crate) struct Wrong(Vec<FieldProblem>);

impl Wrong {
    pub(crate) fn add(&mut self, path: &str, message: impl Into<String>) {
        self.0.push(FieldProblem {
            path: path.to_owned(),
            message: message.into(),
        });
    }

    /// Notes a text over its length.
    pub(crate) fn length(&mut self, path: &str, text: &str, most: usize) {
        if text.chars().count() > most {
            self.add(path, format!("must be at most {most} characters"));
        }
    }

    pub(crate) fn into_problems(self) -> Vec<FieldProblem> {
        self.0
    }

    /// The value, or the refusal with everything that is wrong.
    pub(crate) fn or<T>(self, value: T) -> Result<T, Problem> {
        self.or_with(value, check_details)
    }

    /// The same with a refusal of its own.
    pub(crate) fn or_with<T>(
        self,
        value: T,
        refusal: fn(Vec<FieldProblem>) -> Problem,
    ) -> Result<T, Problem> {
        if self.0.is_empty() {
            return Ok(value);
        }
        Err(refusal(self.0))
    }
}

/// The name of a host as it is compared: small letters, no dot at the end, letters of other scripts in their ASCII form.
/// Nothing when the text is no such name.
pub(crate) fn host_name(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('.');
    // A browser would read `%61` as a letter. A name that somebody wrote like that is none.
    let is_plain = !text.contains('%');
    let Some(Host::Domain(name)) = is_plain.then(|| Host::parse(text).ok()).flatten() else {
        return None;
    };
    let is_label = |label: &str| {
        let is_letter = |one: u8| one.is_ascii_alphanumeric() || one == b'-';
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(is_letter)
    };
    let is_name = name.contains('.') && name.len() <= 253 && name.split('.').all(is_label);
    is_name.then_some(name)
}

/// The host of a web address, or nothing when the text is none.
pub(crate) fn host_of_link(text: &str) -> Option<String> {
    let (scheme, rest) = text.trim().split_once("://")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#', '\\']).next()?;
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = host.split_once(':').map_or(host, |(host, _)| host);
    host_name(host)
}

/// Whether a host is this one or stands below it.
pub(crate) fn is_at_or_below(host: &str, upper: &str) -> bool {
    host == upper
        || host
            .strip_suffix(upper)
            .is_some_and(|rest| rest.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_is_compared_in_small_letters_without_its_last_dot() {
        for (text, name) in [
            ("GitHub.com.", Some("github.com")),
            (" api.example.com ", Some("api.example.com")),
            ("localhost", None),
            ("https://example.com", None),
            ("example..com", None),
            ("-a.example.com", None),
            ("", None),
        ] {
            assert_eq!(host_name(text).as_deref(), name, "{text:?}");
        }
    }

    #[test]
    fn the_host_of_a_link_is_the_one_a_browser_opens() {
        for (text, host) in [
            ("https://Example.com/ada?x=1", Some("example.com")),
            ("http://example.com:8080#top", Some("example.com")),
            ("https://example.test@example.com/", Some("example.com")),
            ("https://example.com\\@example.test", Some("example.com")),
            ("mailto:ada@example.com", None),
            ("example.com/ada", None),
        ] {
            assert_eq!(host_of_link(text).as_deref(), host, "{text:?}");
        }
    }

    #[test]
    fn a_name_that_only_ends_alike_is_another_host() {
        assert!(is_at_or_below("example.com", "example.com"));
        assert!(is_at_or_below("a.b.example.com", "example.com"));
        assert!(!is_at_or_below("notexample.com", "example.com"));
        assert!(!is_at_or_below("com", "example.com"));
    }
}
