// SPDX-License-Identifier: Apache-2.0
//! Where the web workspace stands, for the links of a message.

use ever_pinler_core::env::{DeclaredEnv, EnvVar};
use url::Url;

/// The origin of the web workspace.
pub const PUBLIC_URL: &str = "PINLER_PUBLIC_URL";
/// The origin of signing in, for the links when [`PUBLIC_URL`] is not set.
pub const AUTH_URL: &str = "PINLER_AUTH_URL";

/// What a channel says when the address of the web workspace is none.
pub const NOT_AN_ORIGIN: &str = "Set PINLER_PUBLIC_URL to the origin of the web workspace.";

/// The two variables, for the manifest of a channel.
#[must_use]
pub fn variables() -> [EnvVar; 2] {
    [
        EnvVar::optional(
            PUBLIC_URL,
            "The origin of the web workspace, for the links of an alert.",
        ),
        EnvVar::optional(
            AUTH_URL,
            "The origin of signing in, for the links of an alert when PINLER_PUBLIC_URL is not set.",
        ),
    ]
}

/// The origin of the web workspace, or None when nobody set one.
///
/// # Errors
///
/// [`NOT_AN_ORIGIN`] when the value is no web address, or holds a name or a password.
pub fn web(env: &DeclaredEnv) -> Result<Option<String>, &'static str> {
    let address = env.get(PUBLIC_URL).or_else(|| env.get(AUTH_URL));
    let origin = address.map(|text| origin_of(text).ok_or(NOT_AN_ORIGIN));
    origin.transpose()
}

fn origin_of(text: &str) -> Option<String> {
    let url = Url::parse(text).ok()?;
    let is_web = matches!(url.scheme(), "https" | "http");
    let has_credentials = !url.username().is_empty() || url.password().is_some();
    (is_web && !has_credentials).then(|| url.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;

    use super::*;

    fn read(public: &str, sign_in: &str) -> Result<Option<String>, &'static str> {
        let named = [(PUBLIC_URL, public), (AUTH_URL, sign_in)];
        let named = named.map(|(name, value)| (name.to_owned(), value.to_owned()));
        let source: HashMap<String, String> = HashMap::from(named);
        let env = Env::from_source(source).declared(&variables());
        web(&env.expect("both are optional"))
    }

    #[test]
    fn the_public_address_counts_before_the_one_of_signing_in() {
        let app = Ok(Some("https://app.example.com".to_owned()));
        assert_eq!(read("HTTPS://App.Example.com:443/base?a=1", ""), app);
        assert_eq!(read("https://app.example.com", "mailto:a@example.com"), app);
        assert_eq!(read("", "https://app.example.com/"), app);
        assert_eq!(read("", ""), Ok(None));
    }

    #[test]
    fn an_address_that_is_no_origin_says_what_to_set() {
        let wrong = [
            "ftp://app.example.com",
            "javascript:alert(1)",
            "app.example.com",
            "https://user:made-up@app.example.com",
            "https://user@app.example.com",
        ];
        for text in wrong {
            assert_eq!(read(text, ""), Err(NOT_AN_ORIGIN), "{text}");
            assert_eq!(read("", text), Err(NOT_AN_ORIGIN), "{text}");
        }
    }
}
