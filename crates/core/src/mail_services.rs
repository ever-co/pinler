// SPDX-License-Identifier: Apache-2.0
//! The hosts through which a mail leaves to a person. Only the module `delivery` sends one, because only it asks whether
//! that person may be written to, and how many mails are enough. So whoever lets somebody else name a host asks here
//! first.
//!
//! The list is `tools/mail-service-hosts.json`, which the guard `tools/check-one-way-out.mjs` reads too.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

/// What is said to whoever tries another way.
pub const ONE_WAY_OUT: &str =
    "Only `delivery` sends mail to a person. Queue the message with `delivery.send@1`.";

const LIST: &str = include_str!("../../../tools/mail-service-hosts.json");

#[derive(Deserialize)]
struct List {
    services: BTreeMap<String, Service>,
}

#[derive(Deserialize)]
struct Service {
    /// Names of hosts. A `*` stands for a region, such as `eu-west-1`.
    hosts: Vec<String>,
}

/// None when the list cannot be read, which a test rules out.
static HOSTS: LazyLock<Option<Vec<String>>> = LazyLock::new(|| {
    let list: List = serde_json::from_str(LIST).ok()?;
    let services = list.services.into_values();
    Some(services.flat_map(|service| service.hosts).collect())
});

/// Whether this host belongs to a service that sends mail.
#[must_use]
pub fn is_one(host: &str) -> bool {
    let host = parts(host);
    any(|known| known.len() == host.len() && ends_with(known, &host))
}

/// Whether such a host is this domain or stands below it.
#[must_use]
pub fn is_one_below(domain: &str) -> bool {
    let domain = parts(domain);
    any(|known| ends_with(known, &domain))
}

/// Without a list every host counts as one, so a broken list opens nothing.
fn any(fits: impl Fn(&[&str]) -> bool) -> bool {
    HOSTS.as_ref().is_none_or(|hosts| {
        let known = hosts.iter().map(|host| host.split('.').collect::<Vec<_>>());
        known.into_iter().any(|known| fits(&known))
    })
}

/// The parts of a name in small letters. A dot at its end changes nothing about where it leads.
fn parts(name: &str) -> Vec<String> {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    name.split('.').map(str::to_owned).collect()
}

fn ends_with(known: &[&str], name: &[String]) -> bool {
    let both = known.iter().rev().zip(name.iter().rev());
    name.len() <= known.len()
        && both
            .into_iter()
            .all(|(known, part)| known == part || (*known == "*" && is_region(part)))
}

/// A region has a dash in its name. `s3` stands at the same place of a name and is a service, not a region.
fn is_region(part: &str) -> bool {
    part.contains('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read() {
        assert!(HOSTS.as_ref().is_some_and(|hosts| hosts.len() > 5));
    }

    #[test]
    fn a_host_is_known_in_every_form_that_leads_there() {
        for host in [
            "api.resend.com",
            "API.Resend.com",
            "api.resend.com.",
            "email.eu-west-1.amazonaws.com",
            "email.cn-north-1.amazonaws.com.cn",
        ] {
            assert!(is_one(host), "{host}");
        }
        for host in [
            "",
            "resend.com",
            "api.resend.com.example.com",
            "x.api.resend.com",
            "s3.eu-west-1.amazonaws.com",
            "email.amazonaws.com",
        ] {
            assert!(!is_one(host), "{host}");
        }
    }

    #[test]
    fn a_domain_with_such_a_host_below_it_is_known() {
        for domain in ["resend.com", "api.resend.com", "amazonaws.com", "com"] {
            assert!(is_one_below(domain), "{domain}");
        }
        assert!(is_one_below("eu-west-1.amazonaws.com"));
        for domain in ["example.com", "s3.amazonaws.com", "esend.com"] {
            assert!(!is_one_below(domain), "{domain}");
        }
    }
}
