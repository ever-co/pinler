// SPDX-License-Identifier: Apache-2.0
//! The hosts a service may be called at.

use ever_pinler_catalog_api::{Provider, own_origin};
use serde_json::Value;
use url::Url;

use crate::call::CallError;
use crate::template::{Template, TemplateError};

/// The hosts that the file of a service names. In a pattern `*` stands for one word of a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reach {
    origin: Template,
    /// The host of the origin, or nothing when a person gives the whole address.
    own: Option<String>,
    extra: Vec<String>,
}

impl Reach {
    pub(crate) fn of(provider: &Provider) -> Result<Self, TemplateError> {
        let is_given = provider.origin.starts_with("${");
        let extra = provider.extra_origins.iter();
        Ok(Self {
            origin: Template::read(&provider.origin)?,
            own: (!is_given).then(|| pattern_of(&provider.origin)),
            extra: extra.map(|origin| pattern_of(origin)).collect(),
        })
    }

    /// Refuses an address outside of these hosts, one without encryption and one with a name or a password in it.
    pub(crate) fn check(&self, url: &Url, scope: &Value) -> Result<(), CallError> {
        let host = host_of(url);
        let has_login = !url.username().is_empty() || url.password().is_some();
        let is_own = match &self.own {
            Some(own) => fits(own, &host),
            None => self.given_host(scope).is_some_and(|given| given == host),
        };
        let is_named = is_own || self.extra.iter().any(|extra| fits(extra, &host));
        if url.scheme() == "https" && !has_login && is_named {
            return Ok(());
        }
        Err(CallError::Outside(host))
    }

    /// The same for an address the service gave or led a call to. When a person named the server, that is the server
    /// itself and no other host, so an answer of their server cannot send a call anywhere else.
    pub(crate) fn check_led(&self, url: &Url, scope: &Value) -> Result<(), CallError> {
        self.check(url, scope)?;
        if self.takes_credentials(url, scope) {
            return Ok(());
        }
        Err(CallError::Outside(host_of(url)))
    }

    /// Whether the credentials of a connection go along to this address: to every host the file names, but only to the
    /// server itself when a person named it.
    pub(crate) fn takes_credentials(&self, url: &Url, scope: &Value) -> bool {
        self.own.is_some()
            || self
                .given_host(scope)
                .is_some_and(|given| given == host_of(url))
    }

    /// The host and port of the server a person named, when it is a public origin over https.
    fn given_host(&self, scope: &Value) -> Option<String> {
        let origin = self.origin.fill_text(scope, str::to_owned).ok()??;
        let origin = own_origin(&origin)?;
        Url::parse(&origin).ok().as_ref().map(host_of)
    }
}

/// The host of an address in a file, with `*` in the words that hold a value.
fn pattern_of(origin: &str) -> String {
    let rest = origin.strip_prefix("https://").unwrap_or(origin);
    let host = rest.split('/').next().unwrap_or_default();
    let mut pattern = String::new();
    let mut rest = host;
    while let Some((before, after)) = rest.split_once("${") {
        pattern.push_str(before);
        pattern.push('*');
        rest = after.split_once('}').map_or("", |(_, rest)| rest);
    }
    pattern.push_str(rest);
    let words = pattern.split('.');
    let words = words.map(|word| if word.contains('*') { "*" } else { word });
    words.collect::<Vec<_>>().join(".")
}

fn host_of(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    let port = url.port().map(|port| format!(":{port}"));
    format!("{host}{}", port.unwrap_or_default())
}

fn fits(pattern: &str, host: &str) -> bool {
    let wanted: Vec<&str> = pattern.split('.').collect();
    let words: Vec<&str> = host.split('.').collect();
    let mut pairs = wanted.iter().zip(&words);
    let is_same = |(wanted, word): (&&str, &&str)| *wanted == "*" || wanted == word;
    wanted.len() == words.len() && pairs.all(is_same)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_becomes_a_star_for_its_word() {
        assert_eq!(pattern_of("https://api.example.com/v1"), "api.example.com");
        assert_eq!(
            pattern_of("https://${access.shop}.example.com"),
            "*.example.com"
        );
        assert_eq!(
            pattern_of("https://a-${input.site}.example.com"),
            "*.example.com"
        );
        assert_eq!(pattern_of("https://*.example.net"), "*.example.net");
    }

    #[test]
    fn a_server_a_person_names_is_the_one_host_its_answers_and_credentials_reach() {
        let reach = Reach {
            origin: Template::read("${access.server}").expect("a template"),
            own: None,
            extra: vec!["auth.example.com".to_owned()],
        };
        let scope = serde_json::json!({ "access": { "server": "https://Social.Example" } });
        let at = |address: &str| Url::parse(address).expect("an address");
        let own = at("https://social.example/api/v1/accounts");
        assert_eq!(reach.check(&own, &scope), Ok(()));
        assert_eq!(reach.check_led(&own, &scope), Ok(()));
        assert!(reach.takes_credentials(&own, &scope));
        let extra = at("https://auth.example.com/token");
        assert_eq!(
            reach.check(&extra, &scope),
            Ok(()),
            "a fixed host of the file"
        );
        assert!(
            !reach.takes_credentials(&extra, &scope),
            "no credentials there"
        );
        let outside = CallError::Outside("auth.example.com".to_owned());
        assert_eq!(
            reach.check_led(&extra, &scope),
            Err(outside),
            "no answer leads there"
        );
        let other_port = at("https://social.example:8443/api");
        assert!(reach.check(&other_port, &scope).is_err());
        for named in [
            "http://social.example",
            "https://10.0.0.1",
            "https://nas.lan",
        ] {
            let scope = serde_json::json!({ "access": { "server": named } });
            let url = at(&format!("{named}/api"));
            assert!(reach.check(&url, &scope).is_err(), "{named}");
            assert!(!reach.takes_credentials(&url, &scope), "{named}");
        }
    }

    #[test]
    fn a_star_is_one_word() {
        assert!(fits("*.example.com", "shop.example.com"));
        assert!(!fits("*.example.com", "a.shop.example.com"));
        assert!(!fits("*.example.com", "example.com"));
        assert!(!fits("api.example.com", "api.example.com:8443"));
    }
}
