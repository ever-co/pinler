// SPDX-License-Identifier: Apache-2.0
//! Mail servers in the operator's own network that some workspaces may use.

use std::str::FromStr;

use url::Host;

/// The names or addresses of these servers, as `mail.internal, 10.0.0.5`. Which workspaces may use them is decided by the
/// host of plugins. Any other server at a private address is refused, also one of these by another name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InsideServers(Vec<String>);

impl InsideServers {
    /// Every mail server has a public address.
    pub const NONE: Self = Self(Vec::new());

    /// Whether the operator named this server.
    pub(crate) fn holds(&self, host: &str) -> bool {
        self.0.iter().any(|inside| inside == host)
    }
}

impl FromStr for InsideServers {
    type Err = String;

    /// What cannot be read is not repeated, because it can hold a password.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let entries = text.split(',').map(str::trim);
        let entries = entries.filter(|entry| !entry.is_empty());
        let servers = entries.map(|entry| Host::parse(entry).map(|host| host.to_string()));
        let servers = servers.collect::<Result<_, _>>();
        servers.map(Self).map_err(|_| {
            "it lists names of servers, as mail.internal, 10.0.0.5, without a port or a password"
                .to_owned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_inside_when_the_operator_names_it() {
        let inside: InsideServers = "Mail.internal, 10.0.0.5,".parse().expect("servers");
        for (host, is_inside) in [
            ("mail.internal", true),
            ("10.0.0.5", true),
            ("10.0.0.6", false),
            ("other.mail.internal", false),
            ("internal", false),
        ] {
            assert_eq!(inside.holds(host), is_inside, "{host}");
        }
        assert!(!InsideServers::NONE.holds("mail.internal"));
    }

    #[test]
    fn a_whole_address_is_refused_without_repeating_it() {
        for wrong in ["mail.internal:587", "smtp://ada:made-up@mail.internal"] {
            let refused = wrong.parse::<InsideServers>().expect_err(wrong);
            assert!(!refused.contains("made-up"), "{refused}");
        }
    }
}
