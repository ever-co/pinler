// SPDX-License-Identifier: Apache-2.0
//! The client itself: for every address the same steps, from the check of the host to the answer.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_plugin_api::outbound::{
    CallOptions, HttpRequest, HttpStream, LeadsTo, LookupGate, Outbound, OutboundError, Reason,
    redirect,
};
use rustls::ClientConfig;
use tokio::sync::Semaphore;
use tokio::time::{Instant, timeout, timeout_at};
use url::{Host, Url};

use crate::address::AddressKind;
use crate::certificates::{self, CertificatesError};
use crate::connection::connect;
use crate::exchange::{Arrived, Limits, exchange, prepare, too_late};
use crate::inside::InsideServers;
use crate::lookups::Lookups;
use crate::permission::{Reach, check_url};
use crate::redirect::may_have_acted;
use crate::resolver::Resolver;
use crate::settings::FetchSettings;
use crate::shares::Shares;
use crate::test_hosts::{TestHosts, is_invented};

/// No call runs longer, whatever it asks for.
const LONGEST_CALL: Duration = Duration::from_hours(24);
const LONGEST_TEXT_LOOKUP: Duration = Duration::from_secs(20);

/// The guarded client. It makes one connection for each request, to exactly the address it checked.
pub struct Client {
    resolver: Arc<dyn Resolver>,
    lookups: Lookups,
    pub(crate) encryption: Arc<ClientConfig>,
    test_hosts: Option<TestHosts>,
    pub(crate) inside: InsideServers,
    pub(crate) connecting: Duration,
    pub(crate) shares: Shares,
}

/// Where a connection is to go, before its name is looked up.
pub(crate) struct Destination<'a> {
    pub(crate) host: &'a str,
    /// The address, when the host is one and no name.
    pub(crate) address: Option<IpAddr>,
    pub(crate) port: u16,
    pub(crate) reach: Reach,
    pub(crate) gate: Option<&'a LookupGate>,
    /// The places for look-ups of the one who asks, beside the ones of the gate.
    pub(crate) own_lookups: Option<Arc<Semaphore>>,
}

impl Client {
    /// A client that looks names up with `resolver`. It fails over a certificate of the operator that cannot be used.
    pub fn new(
        settings: FetchSettings,
        resolver: Arc<dyn Resolver>,
    ) -> Result<Self, CertificatesError> {
        Ok(Self {
            lookups: Lookups::new(resolver.clone()),
            resolver,
            encryption: certificates::client_config(&settings.certificates)?,
            test_hosts: settings.test_hosts,
            inside: settings.inside,
            connecting: settings.connecting,
            shares: Shares::default(),
        })
    }

    /// Where this address can be reached.
    async fn places(
        &self,
        url: &Url,
        options: &CallOptions,
        deadline: Instant,
    ) -> Result<Vec<SocketAddr>, OutboundError> {
        let host = check_url(url, options)?;
        let address = match url.host() {
            Some(Host::Ipv4(address)) => Some(IpAddr::V4(address)),
            Some(Host::Ipv6(address)) => Some(IpAddr::V6(address)),
            _ => None,
        };
        let gate = options.lookup_gate.as_ref();
        let own = options.workspace.map(|one| self.shares.lookups(one, gate));
        let destination = Destination {
            host,
            address,
            port: url.port_or_known_default().unwrap_or_default(),
            reach: Reach::of(host, options),
            gate,
            own_lookups: own,
        };
        self.addresses(destination, deadline).await
    }

    /// The places of a destination, the first one first. Its name is looked up once, and nothing is sent before every
    /// address has passed.
    pub(crate) async fn addresses(
        &self,
        to: Destination<'_>,
        deadline: Instant,
    ) -> Result<Vec<SocketAddr>, OutboundError> {
        let Destination { host, port, .. } = to;
        if let Some(invented) = self.invented(host, port) {
            return invented.map(|place| vec![place]);
        }
        let found = if let Some(address) = to.address {
            vec![address]
        } else {
            let lookups = &self.lookups;
            let found = lookups.addresses(host, to.gate, to.own_lookups, deadline);
            found.await?
        };
        let addresses = to.reach.choose(host, &found)?.into_iter();
        Ok(addresses
            .map(|address| SocketAddr::new(address, port))
            .collect())
    }

    /// Whether every place is a public one. An invented site counts as public, wherever it is served.
    fn leads_to(&self, url: &Url, places: &[SocketAddr]) -> LeadsTo {
        let host = url.host_str().unwrap_or_default();
        let port = url.port_or_known_default().unwrap_or_default();
        let is_public = |place: &SocketAddr| AddressKind::of(place.ip()) == AddressKind::Public;
        if self.invented(host, port).is_some() || places.iter().all(is_public) {
            return LeadsTo::Public;
        }
        LeadsTo::OwnNetwork
    }

    /// The place of an invented site. None: the name can be a real one.
    fn invented(&self, host: &str, port: u16) -> Option<Result<SocketAddr, OutboundError>> {
        let test_hosts = self.test_hosts.as_ref()?;
        if let Some(place) = test_hosts.place(host, port) {
            return Some(Ok(place));
        }
        is_invented(host).then(|| {
            let log = format!("{host} is an invented name");
            Err(OutboundError::new(Reason::NameNotFound, log))
        })
    }

    async fn ask(
        &self,
        request: &HttpRequest,
        deadline: Instant,
    ) -> Result<Arrived, OutboundError> {
        let prepared = prepare(request)?;
        let places = self.places(&request.url, &request.options, deadline);
        let places = places.await?;
        let host = request.url.host_str().unwrap_or_default();
        let end = deadline.min(Instant::now() + self.connecting);
        let wire = connect(&request.url, &places, &self.encryption, end).await?;
        let limits = Limits {
            host: host.to_owned(),
            deadline,
            max_bytes: request.options.max_bytes,
        };
        let answer = timeout_at(deadline, exchange(wire, prepared, limits)).await;
        let answer = answer.map_err(|_| too_late(host))??;
        tracing::debug!(host, status = answer.status, "another server answered");
        Ok(answer)
    }
}

impl std::fmt::Debug for Client {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Client")
    }
}

#[async_trait]
impl Outbound for Client {
    async fn open(&self, mut request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let longest = Duration::from_millis(request.options.timeout_ms).min(LONGEST_CALL);
        let deadline = Instant::now() + longest;
        let mut followed = 0;
        let mut acted = false;
        loop {
            let answer = self.ask(&request, deadline).await;
            let answer = answer.map_err(|error| if acted { after_acting(error) } else { error })?;
            let headers = answer.headers.iter();
            let location = headers.clone().find(|(name, _)| name == "location");
            let location = location.map(|(_, location)| location.as_str());
            let Some(next) = redirect(&request, answer.status, location, followed)? else {
                return Ok(HttpStream {
                    status: answer.status,
                    url: request.url,
                    headers: answer.headers,
                    body: Box::new(answer.body),
                });
            };
            acted |= may_have_acted(request.method, answer.status);
            followed += 1;
            request = next;
        }
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        let name = name.to_ascii_lowercase();
        if let Some(invented) = self.invented(&name, 0) {
            return invented.map(|_| Vec::new());
        }
        let found = timeout(LONGEST_TEXT_LOOKUP, self.resolver.text_records(&name)).await;
        found.unwrap_or_else(|_| {
            let log = format!("{name}: The host name could not be resolved in time.");
            Err(OutboundError::new(Reason::NameNotResolved, log))
        })
    }

    async fn look_up(&self, url: &Url, options: &CallOptions) -> Result<LeadsTo, OutboundError> {
        let longest = Duration::from_millis(options.timeout_ms).min(LONGEST_CALL);
        let places = self.places(url, options, Instant::now() + longest).await?;
        Ok(self.leads_to(url, &places))
    }
}

/// The first request arrived and may have done its work, so no later failure may say that nothing left.
fn after_acting(error: OutboundError) -> OutboundError {
    let reason = match error.reason {
        Reason::ConnectionTimedOut | Reason::NameNotResolved | Reason::NoPlace => Reason::TimedOut,
        Reason::ConnectionRefused => Reason::ConnectionClosed,
        reason => reason,
    };
    OutboundError { reason, ..error }
}
