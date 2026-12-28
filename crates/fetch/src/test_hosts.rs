// SPDX-License-Identifier: Apache-2.0
//! Names that stand for invented sites. Three endings are set aside for tests and belong to nobody, so outside production no
//! name server is asked about them. The three domains set aside for examples have real servers, so their names are invented
//! only where a test serves them itself.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;

/// The endings nobody can register.
const ENDINGS: [&str; 3] = [".test", ".example", ".invalid"];
/// The domains that stand in examples. Nobody can own a name in them.
const DOMAINS: [&str; 3] = ["example.com", "example.net", "example.org"];

/// Where the invented sites of a test are served, as `shop.test=127.0.0.1:4390, *.example.org=127.0.0.1`. With a port,
/// calls go there whatever port the address of the site has, so a site at `https://shop.test/` can be served by a test. A
/// star stands for one label, as in a certificate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestHosts(HashMap<String, Place>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    address: IpAddr,
    port: Option<u16>,
}

impl TestHosts {
    /// Where a name is served, when it is one of these.
    pub(crate) fn place(&self, name: &str, port: u16) -> Option<SocketAddr> {
        let of_its_domain = || {
            let (_, domain) = name.split_once('.')?;
            self.0.get(&format!("*.{domain}"))
        };
        let place = self.0.get(name).or_else(of_its_domain)?;
        Some(SocketAddr::new(place.address, place.port.unwrap_or(port)))
    }
}

/// Whether a name can only be an invented one.
pub(crate) fn is_invented(name: &str) -> bool {
    let name = name.trim_end_matches('.');
    ENDINGS.iter().any(|ending| name.ends_with(ending))
}

/// Whether a name is one of examples, or in one of their domains.
fn is_of_examples(name: &str) -> bool {
    let is_in = |domain: &&str| {
        let before = name.strip_suffix(*domain);
        before.is_some_and(|before| before.is_empty() || before.ends_with('.'))
    };
    DOMAINS.iter().any(is_in)
}

impl FromStr for TestHosts {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let entries = text.split(',').map(str::trim);
        let entries = entries.filter(|entry| !entry.is_empty()).map(entry);
        entries.collect::<Result<_, _>>().map(Self)
    }
}

fn entry(text: &str) -> Result<(String, Place), String> {
    let (name, place) = text
        .split_once('=')
        .ok_or_else(|| format!("{text} must look like shop.test=127.0.0.1:4390"))?;
    let name = name.trim().to_ascii_lowercase();
    if !is_invented(&name) && !is_of_examples(&name) {
        let (endings, domains) = (ENDINGS.join(", "), DOMAINS.join(", "));
        return Err(format!(
            "{name} must end with one of {endings}, or be a name in one of {domains}"
        ));
    }
    let place = place.trim();
    let whole = place.parse::<SocketAddr>().map(|whole| Place {
        address: whole.ip(),
        port: Some(whole.port()),
    });
    let alone = || {
        place.parse().map(|address| Place {
            address,
            port: None,
        })
    };
    let read = whole.or_else(|_| alone());
    let read = read.map_err(|_| format!("{place} is no address of a computer"))?;
    Ok((name, read))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invented_site_is_where_the_setting_says() {
        let hosts: TestHosts = "shop.test=127.0.0.1:4390, Blog.example = ::1,"
            .parse()
            .expect("hosts");
        let place = |name| hosts.place(name, 443).map(|place| place.to_string());
        assert_eq!(place("shop.test").as_deref(), Some("127.0.0.1:4390"));
        assert_eq!(place("blog.example").as_deref(), Some("[::1]:443"));
        assert_eq!(place("other.test"), None);
    }

    #[test]
    fn a_star_serves_every_site_of_a_domain() {
        let hosts: TestHosts = "*.example.org=127.0.0.1:4390,shop.example.org=127.0.0.1:4391"
            .parse()
            .expect("hosts");
        let place = |name| hosts.place(name, 443).map(|place| place.port());
        assert_eq!(place("blog.example.org"), Some(4390));
        assert_eq!(place("shop.example.org"), Some(4391));
        for other in ["example.org", "a.blog.example.org", "blog.example.net"] {
            assert_eq!(place(other), None, "{other}");
        }
    }

    #[test]
    fn a_name_somebody_can_own_is_refused() {
        for wrong in [
            "pinler.com=127.0.0.1",
            "counterexample.com=127.0.0.1",
            "*=127.0.0.1",
            "shop.test",
            "shop.test=here",
            "test=1.1.1.1",
        ] {
            let refused = wrong.parse::<TestHosts>().expect_err(wrong);
            assert_ne!(refused, "");
        }
    }
}
