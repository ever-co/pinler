// SPDX-License-Identifier: Apache-2.0
//! What an operator sets for calls to other servers.

use std::time::Duration;

use ever_pinler_core::env::{ConfigError, DeclaredEnv, EnvVar};
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject as _;

use crate::inside::InsideServers;
use crate::test_hosts::TestHosts;

const CERTIFICATES: &str = "PINLER_EXTRA_CA_CERTS";
/// The name under which the old server read the same file.
const OLD_CERTIFICATES: &str = "NODE_EXTRA_CA_CERTS";
const TEST_HOSTS: &str = "PINLER_TEST_HOSTS";
const INSIDE: &str = "PINLER_MAIL_SERVERS_INSIDE";

/// The settings of a client.
#[derive(Debug, Clone)]
pub struct FetchSettings {
    /// Certificates that are trusted beside the public ones, for servers inside a company.
    pub certificates: Vec<CertificateDer<'static>>,
    /// Invented sites. None: this is production, where every name is looked up.
    pub test_hosts: Option<TestHosts>,
    /// The mail servers at private addresses that a workspace may use.
    pub inside: InsideServers,
    /// The longest wait for a connection, all addresses of a name together.
    pub connecting: Duration,
}

/// As long as the server before this one waited.
const CONNECTING: Duration = Duration::from_secs(10);

impl FetchSettings {
    /// The variables an operator sets.
    #[must_use]
    pub fn variables() -> Vec<EnvVar> {
        let certificates =
            "A file with certificates (PEM) that are trusted beside the public ones.";
        let hosts = "Where the invented sites of a test are served, as shop.test=127.0.0.1:4390. \
            Not for a server in production.";
        let inside = "Mail servers in your own network, as mail.internal, 10.0.0.5. Your own workspace and the ones of \
            teams may use them; one that somebody made for themselves, a visitor and the demo never do. Any other mail \
            server at a private address is refused.";
        vec![
            EnvVar::optional(CERTIFICATES, certificates),
            EnvVar::optional(OLD_CERTIFICATES, certificates).kept_name(),
            EnvVar::optional(TEST_HOSTS, hosts),
            EnvVar::optional(INSIDE, inside),
        ]
    }

    /// Reads them. `production` is a server for many customers, where no site is invented.
    pub fn read(env: &DeclaredEnv, production: bool) -> Result<Self, ConfigError> {
        let test_hosts = env.parse::<TestHosts>(TEST_HOSTS)?;
        if production && test_hosts.is_some() {
            return Err(malformed(
                TEST_HOSTS,
                "it is for tests, and this is production",
            ));
        }
        Ok(Self {
            certificates: certificates(env)?,
            test_hosts: (!production).then(|| test_hosts.unwrap_or_default()),
            inside: env.parse(INSIDE)?.unwrap_or_default(),
            connecting: CONNECTING,
        })
    }
}

fn certificates(env: &DeclaredEnv) -> Result<Vec<CertificateDer<'static>>, ConfigError> {
    let set = |name| Some((name, env.get(name)?));
    let Some((name, path)) = set(CERTIFICATES).or_else(|| set(OLD_CERTIFICATES)) else {
        return Ok(Vec::new());
    };
    let wrong = |error| malformed(name, format!("{path} cannot be read: {error}"));
    let found = CertificateDer::pem_file_iter(path).map_err(wrong)?;
    let found: Vec<_> = found.collect::<Result<_, _>>().map_err(wrong)?;
    if found.is_empty() {
        return Err(malformed(name, format!("{path} holds no certificate")));
    }
    Ok(found)
}

fn malformed(name: &str, reason: impl Into<String>) -> ConfigError {
    ConfigError::Malformed {
        name: name.to_owned(),
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;

    use super::*;

    fn read(pairs: &[(&str, &str)], production: bool) -> Result<FetchSettings, ConfigError> {
        let values: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let declared = Env::from_source(values).declared(&FetchSettings::variables());
        FetchSettings::read(&declared.expect("nothing is required"), production)
    }

    #[test]
    fn production_invents_no_site() {
        let production = read(&[], true).expect("settings");
        assert_eq!(production.test_hosts, None);
        let sites = [(TEST_HOSTS, "shop.test=127.0.0.1")];
        let refused = read(&sites, true).expect_err("this is production");
        assert!(refused.to_string().contains(TEST_HOSTS), "{refused}");

        let home = read(&sites, false).expect("settings");
        assert!(home.test_hosts.is_some());
    }

    #[test]
    fn a_mail_server_in_the_own_network_is_named_by_the_operator() {
        let none = read(&[], true).expect("settings");
        assert_eq!(none.inside, InsideServers::NONE);
        let named = read(&[(INSIDE, "mail.internal")], true).expect("settings");
        assert!(named.inside.holds("mail.internal"));
        let refused = read(&[(INSIDE, "smtp://mail.internal")], true);
        let refused = refused.expect_err("no plain name").to_string();
        assert!(refused.contains(INSIDE), "{refused}");
    }

    #[test]
    fn a_file_of_certificates_that_cannot_be_read_stops_the_start() {
        for name in [CERTIFICATES, OLD_CERTIFICATES] {
            let refused = read(&[(name, "no/such/file.pem")], false).expect_err(name);
            assert!(refused.to_string().contains(name), "{refused}");
        }
        let no_certificate = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        assert!(read(&[(CERTIFICATES, no_certificate)], false).is_err());
    }
}
