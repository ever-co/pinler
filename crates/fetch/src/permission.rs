// SPDX-License-Identifier: Apache-2.0
//! Where a call may go. Everything here is asked again for every address an answer leads to.

use std::net::IpAddr;

use ever_pinler_plugin_api::outbound::{AllowedHost, CallOptions, OutboundError, Reason};
use url::Url;

use crate::address::AddressKind;

/// How far a call to one host reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Public,
    /// Wherever the operator pointed it.
    Operator,
}

impl Reach {
    /// Only an entry the operator is behind opens a private address. That a call asks for one opens nothing.
    pub(crate) fn of(host: &str, options: &CallOptions) -> Self {
        Self::among(host, options.allowed_hosts.as_deref().unwrap_or_default())
    }

    /// The same, from the entries themselves.
    pub(crate) fn among(host: &str, granted: &[AllowedHost]) -> Self {
        let is_operators = |granted: &AllowedHost| granted.by_operator && granted.covers(host);
        if granted.iter().any(is_operators) {
            return Self::Operator;
        }
        Self::Public
    }

    pub(crate) const fn allows(self, kind: AddressKind) -> bool {
        match kind {
            AddressKind::Public => true,
            AddressKind::CloudCredentials => false,
            AddressKind::ThisComputer
            | AddressKind::PrivateNetwork
            | AddressKind::LinkLocal
            | AddressKind::Reserved => matches!(self, Self::Operator),
        }
    }

    /// The addresses to connect to, in their order: the ones of the old protocol, then the others. One address that is
    /// not allowed refuses the host, because the next lookup could give that one alone.
    pub(crate) fn choose(self, host: &str, found: &[IpAddr]) -> Result<Vec<IpAddr>, OutboundError> {
        let allowed = |address: &IpAddr| self.allows(AddressKind::of(*address));
        if !found.iter().all(allowed) {
            let log =
                format!("{host}: The site must resolve exclusively to public internet addresses.");
            return Err(OutboundError::new(Reason::AddressNotPublic, log));
        }
        if found.is_empty() {
            let log = format!("{host} has no address");
            return Err(OutboundError::new(Reason::NameNotFound, log));
        }
        let mut chosen = found.to_vec();
        chosen.sort_by_key(IpAddr::is_ipv6);
        Ok(chosen)
    }
}

/// Refuses what can be refused before a name is looked up. Gives back the host.
pub(crate) fn check_url<'a>(url: &'a Url, options: &CallOptions) -> Result<&'a str, OutboundError> {
    let host = url.host_str().unwrap_or_default();
    let refuse = |reason, why: &str| Err(OutboundError::new(reason, format!("{host}: {why}")));
    if host.is_empty() || !matches!(url.scheme(), "http" | "https") {
        return refuse(Reason::SchemeNotAllowed, "only http and https are called");
    }
    if !url.username().is_empty() || url.password().is_some() {
        let why = "an address with a name and a password in it is not called";
        return refuse(Reason::RequestNotValid, why);
    }
    if options.web_ports_only && !matches!(url.port_or_known_default(), Some(80 | 443)) {
        return refuse(
            Reason::PortNotAllowed,
            "only the ports 80 and 443 are called",
        );
    }
    let granted = options.allowed_hosts.as_ref();
    if granted.is_some_and(|granted| !granted.iter().any(|granted| granted.covers(host))) {
        return refuse(
            Reason::HostNotGranted,
            "calls to this host were not granted",
        );
    }
    Ok(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "model.example.com";

    fn named(by_operator: bool) -> CallOptions {
        let host = AllowedHost {
            name: HOST.to_owned(),
            below: false,
            by_operator,
        };
        CallOptions {
            allowed_hosts: Some(vec![host]),
            ..CallOptions::default()
        }
    }

    fn asking(mut options: CallOptions) -> CallOptions {
        options.private_network = true;
        options
    }

    /// Who named the host, whether the call asks for the private network, and the kinds that are reached: public, this
    /// computer, private network, link, reserved, credentials of a cloud.
    #[test]
    fn who_named_a_host_decides_where_it_may_lead() {
        let kinds = [
            AddressKind::Public,
            AddressKind::ThisComputer,
            AddressKind::PrivateNetwork,
            AddressKind::LinkLocal,
            AddressKind::Reserved,
            AddressKind::CloudCredentials,
        ];
        let any = CallOptions::default;
        for (who, options, reached) in [
            ("a project site", any(), "yes no no no no no"),
            (
                "a project site that asks",
                asking(any()),
                "yes no no no no no",
            ),
            ("a workspace", named(false), "yes no no no no no"),
            (
                "a workspace that asks",
                asking(named(false)),
                "yes no no no no no",
            ),
            ("the operator", named(true), "yes yes yes yes yes no"),
            (
                "the operator, asked",
                asking(named(true)),
                "yes yes yes yes yes no",
            ),
        ] {
            let reach = Reach::of(HOST, &options);
            let found = kinds.map(|kind| if reach.allows(kind) { "yes" } else { "no" });
            assert_eq!(found.join(" "), reached, "{who}");
        }
    }

    #[test]
    fn what_the_operator_named_says_nothing_about_another_host() {
        for other in ["other.example.com", "a.model.example.com", "example.com"] {
            assert_eq!(Reach::of(other, &named(true)), Reach::Public, "{other}");
        }
    }

    #[test]
    fn one_private_record_refuses_the_host_and_the_old_addresses_come_first() {
        let records = |text: &str| -> Vec<IpAddr> {
            let parse = |one: &str| one.parse().expect("an address");
            text.split(' ').map(parse).collect()
        };
        let choose = |text: &str| Reach::Public.choose(HOST, &records(text));
        for (found, order) in [
            (
                "2606:4700::1 1.1.1.1 8.8.8.8",
                "1.1.1.1 8.8.8.8 2606:4700::1",
            ),
            ("2606:4700::2 2606:4700::1", "2606:4700::2 2606:4700::1"),
        ] {
            assert_eq!(choose(found).expect("addresses"), records(order));
        }
        let refused = choose("1.1.1.1 10.0.0.8").expect_err("one is private");
        assert_eq!(refused.reason, Reason::AddressNotPublic);
        let none = Reach::Public.choose(HOST, &[]).expect_err("no address");
        assert_eq!(none.reason, Reason::NameNotFound);
    }

    #[test]
    fn an_address_is_refused_before_its_name_is_looked_up() {
        let web_only = CallOptions {
            web_ports_only: true,
            ..CallOptions::default()
        };
        for (address, options, reason) in [
            (
                "ftp://example.com/",
                CallOptions::default(),
                Reason::SchemeNotAllowed,
            ),
            (
                "data:text/plain,hello",
                CallOptions::default(),
                Reason::SchemeNotAllowed,
            ),
            (
                "http://me:made-up@example.com/",
                CallOptions::default(),
                Reason::RequestNotValid,
            ),
            (
                "http://example.com:8080/",
                web_only.clone(),
                Reason::PortNotAllowed,
            ),
            ("https://example.com/", named(false), Reason::HostNotGranted),
        ] {
            let url = Url::parse(address).expect("an address");
            let refused = check_url(&url, &options).expect_err(address);
            assert_eq!(refused.reason, reason, "{address}");
            assert!(!refused.log.contains("made-up"), "{}", refused.log);
        }
        for address in [
            "https://example.com:80/",
            "http://example.com:443/",
            "http://example.com/",
        ] {
            let url = Url::parse(address).expect("an address");
            assert!(check_url(&url, &web_only).is_ok(), "{address}");
        }
    }
}
