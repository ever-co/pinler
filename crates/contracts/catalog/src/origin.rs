// SPDX-License-Identifier: Apache-2.0
//! The address of a server a person names when they connect, for a service that runs on many servers.

use url::{Host, Url};

/// The ends of names that lead to this computer or to a network nearby, wherever they are looked up.
const NEARBY: [&str; 5] = [".localhost", ".local", ".internal", ".lan", ".home.arpa"];

/// What is wrong with the address of a server a person names: it must be `https://`, a host name with a dot, and
/// nothing after the origin. An address in numbers and a local name are refused here. The runner also refuses a name
/// that leads to a private, loopback or link-local address, at every call.
#[must_use]
pub fn own_origin_problems(value: &str) -> Vec<&'static str> {
    let Ok(url) = Url::parse(value) else {
        return vec!["is not an address"];
    };
    let mut problems = Vec::new();
    if url.scheme() != "https" {
        problems.push("must start with https://");
    }
    if !url.username().is_empty() || url.password().is_some() {
        problems.push("may not hold a user or password");
    }
    let is_bare = url.path() == "/" && url.query().is_none() && url.fragment().is_none();
    if !is_bare || !is_only_origin(value) {
        problems.push("must be only the origin, such as https://social.example");
    }
    match url.host() {
        Some(Host::Ipv4(_) | Host::Ipv6(_)) => {
            problems.push("must be a host name, not an address in numbers");
        }
        Some(Host::Domain(name)) if is_public_name(name) => {}
        _ => problems.push("must be a public host name"),
    }
    problems
}

/// The origin of a server a person named, such as `https://social.example`, when nothing is wrong with the address.
#[must_use]
pub fn own_origin(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    own_origin_problems(value)
        .is_empty()
        .then(|| url.origin().ascii_serialization())
}

/// Whether the text is `https://` and a host, with one slash at most after it.
fn is_only_origin(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("https://") else {
        return false;
    };
    let host = rest.strip_suffix('/').unwrap_or(rest);
    !host.is_empty() && !host.contains(['/', '?', '#'])
}

fn is_public_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let is_nearby = name == "localhost" || NEARBY.iter().any(|end| name.ends_with(end));
    name.contains('.') && !is_nearby
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_a_person_names_is_a_public_origin_over_https() {
        for good in [
            "https://own-server.example.com",
            "https://social.example/",
            "https://Social.Example:8443",
        ] {
            assert_eq!(own_origin_problems(good), Vec::<&str>::new(), "{good}");
        }
        assert_eq!(
            own_origin("https://Social.Example:8443/").as_deref(),
            Some("https://social.example:8443")
        );
        let refused = [
            ("http://social.example", "must start with https://"),
            (
                "https://jane:pw@social.example",
                "may not hold a user or password",
            ),
            (
                "https://social.example/api",
                "must be only the origin, such as https://social.example",
            ),
            (
                "https://social.example?a=1",
                "must be only the origin, such as https://social.example",
            ),
            (
                "https://social.example#top",
                "must be only the origin, such as https://social.example",
            ),
            (
                "https://10.0.0.1",
                "must be a host name, not an address in numbers",
            ),
            (
                "https://2130706433",
                "must be a host name, not an address in numbers",
            ),
            (
                "https://[::1]",
                "must be a host name, not an address in numbers",
            ),
            ("https://localhost", "must be a public host name"),
            ("https://intranet", "must be a public host name"),
            ("https://box.home.arpa", "must be a public host name"),
            ("https://api.localhost", "must be a public host name"),
            ("https://nas.lan", "must be a public host name"),
            ("https://metadata.internal", "must be a public host name"),
            ("social.example", "is not an address"),
        ];
        for (value, problem) in refused {
            assert!(own_origin_problems(value).contains(&problem), "{value}");
            assert_eq!(own_origin(value), None, "{value}");
        }
    }
}
