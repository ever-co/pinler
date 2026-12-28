// SPDX-License-Identifier: Apache-2.0
//! Names and their addresses.

use std::net::IpAddr;

use dns_lookup::{AddrInfoHints, LookupError, LookupErrorKind, SockType, getaddrinfo};
use ever_pinler_core::async_trait;
use ever_pinler_plugin_api::outbound::{OutboundError, Reason};
use hickory_resolver::net::NetError;
use hickory_resolver::proto::rr::RData;
use hickory_resolver::{Resolver as NameServers, ResolverBuilder, TokioResolver};
use tokio::sync::oneshot;

/// Looks names up. A test answers for names that do not exist.
#[async_trait]
pub trait Resolver: Send + Sync {
    /// Every address of a name.
    async fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, OutboundError>;

    /// The text records of a name, each one whole. Empty: the name has none.
    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError>;
}

/// Asks the operating system for addresses, so its file of hosts, the names of a cluster and those of a local network
/// work, and the name servers of the system for text records, which it has no call for.
pub struct SystemResolver {
    name_servers: Result<TokioResolver, NetError>,
}

impl SystemResolver {
    /// With the settings of the operating system.
    #[must_use]
    pub fn new() -> Self {
        let name_servers = NameServers::builder_tokio().and_then(ResolverBuilder::build);
        Self { name_servers }
    }
}

impl Default for SystemResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for SystemResolver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SystemResolver")
    }
}

#[async_trait]
impl Resolver for SystemResolver {
    async fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, OutboundError> {
        let (answer, answered) = oneshot::channel();
        let asked = name.to_owned();
        // A thread of its own: the system answers when it likes, and a server that stops must not wait for it.
        let started = std::thread::Builder::new()
            .name("name lookup".to_owned())
            .spawn(move || {
                let _ = answer.send(ask_system(&asked));
            });
        let failed = |why: &dyn std::fmt::Display| {
            OutboundError::new(Reason::NameNotResolved, format!("{name}: {why}"))
        };
        started.map_err(|error| failed(&error))?;
        let found = answered.await.map_err(|error| failed(&error))?;
        found.map_err(|error| unresolved(name, &error))
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        let failed = |error: &NetError| {
            OutboundError::new(Reason::NameNotResolved, format!("{name}: {error}"))
        };
        let name_servers = self.name_servers.as_ref().map_err(failed)?;
        // The dot ends the name, so no name of the own network is tried behind it.
        let whole = format!("{}.", name.trim_end_matches('.'));
        let found = match name_servers.txt_lookup(whole).await {
            Ok(found) => found,
            Err(error) if error.is_nx_domain() => {
                let log = format!("{name} does not exist");
                return Err(OutboundError::new(Reason::NameNotFound, log));
            }
            Err(error) if error.is_no_records_found() => return Ok(Vec::new()),
            Err(error) => return Err(failed(&error)),
        };
        let records = found
            .answers()
            .iter()
            .filter_map(|record| match &record.data {
                RData::TXT(text) => Some(text.txt_data.concat()),
                _ => None,
            });
        Ok(records
            .map(|record| String::from_utf8_lossy(&record).into_owned())
            .collect())
    }
}

fn ask_system(name: &str) -> Result<Vec<IpAddr>, LookupError> {
    let hints = AddrInfoHints {
        socktype: SockType::Stream.into(),
        ..AddrInfoHints::default()
    };
    let found = getaddrinfo(Some(name), None, Some(hints))?;
    let mut addresses = Vec::new();
    for found in found {
        let address = found?.sockaddr.ip();
        if !addresses.contains(&address) {
            addresses.push(address);
        }
    }
    Ok(addresses)
}

fn unresolved(name: &str, error: &LookupError) -> OutboundError {
    let reason = match error.kind() {
        LookupErrorKind::NoName | LookupErrorKind::NoData => Reason::NameNotFound,
        _ => Reason::NameNotResolved,
    };
    OutboundError::new(reason, format!("{name}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_system_knows_its_own_name_and_none_that_cannot_exist() {
        let system = SystemResolver::new();
        let own = system.addresses("localhost").await.expect("an address");
        assert!(own.iter().all(IpAddr::is_loopback), "{own:?}");
        let unknown = system.addresses("pinler.invalid").await;
        let unknown = unknown.expect_err("nobody can have this name");
        // Without a network no name server says that the name does not exist.
        let reasons = [Reason::NameNotFound, Reason::NameNotResolved];
        assert!(reasons.contains(&unknown.reason), "{unknown:?}");
    }
}
