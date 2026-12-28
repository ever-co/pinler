// SPDX-License-Identifier: Apache-2.0
//! Connections that carry no HTTP, for mail servers. They pass the same checks as a request: the host was granted, its name
//! is looked up once, every address found is checked, and the connection goes to one of exactly those.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_plugin_api::outbound::{LookupGate, OutboundError, Reason};
use ever_pinler_plugin_api::wire::{
    MAIL_PORTS, PlainWire, Wire, WireTarget, Wires, may_leave_openly,
};
use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::{Instant, timeout_at};
use url::Host;

use crate::client::{Client, Destination};
use crate::connection::{self, connect_encrypted, connect_openly, encrypt, name_of, no_name};
use crate::permission::Reach;
use crate::socket::Socket;

/// No connection lives longer, whatever it asks for.
const LONGEST_LIFE: Duration = Duration::from_mins(10);
/// Mail servers answer in short lines. More than this without an end is something else.
const LONGEST_LINE: usize = 8 * 1024;
const PIECE: usize = 16 * 1024;
/// How long a workspace waits for a place when it has all its connections open. One of them can be about to end; who waits
/// longer than that only holds up whoever waits for them.
const PATIENCE: Duration = Duration::from_secs(2);

/// A name that nobody answers for holds up other mail servers and no request.
fn gate() -> LookupGate {
    LookupGate {
        name: "net.tcp".to_owned(),
        places: 16,
        wait_ms: 10_000,
    }
}

/// A server that may be reached, and where.
struct Found {
    host: String,
    name: ServerName<'static>,
    addresses: Vec<SocketAddr>,
    limits: Limits,
    /// Its place among the connections of its workspace, given back when it ends.
    place: Option<OwnedSemaphorePermit>,
}

impl Client {
    async fn find(&self, to: &WireTarget) -> Result<Found, OutboundError> {
        let life = Duration::from_millis(to.options.timeout_ms).min(LONGEST_LIFE);
        let deadline = Instant::now() + life;
        let server = check(to)?;
        let host = server.to_string();
        let name = name_of(&server).ok_or_else(|| no_name(&host))?;
        let reach = if to.options.may_go_inside && self.inside.holds(&host) {
            Reach::Operator
        } else {
            Reach::among(&host, &to.options.allowed_hosts)
        };
        let place = match to.options.workspace {
            Some(workspace) => Some(self.place_of(workspace, &host, deadline).await?),
            None => None,
        };
        let gate = gate();
        let own = to.options.workspace;
        let own = own.map(|one| self.shares.lookups(one, Some(&gate)));
        let destination = Destination {
            host: &host,
            address: address_of(&server),
            port: to.port,
            reach,
            gate: Some(&gate),
            own_lookups: own,
        };
        let addresses = self.addresses(destination, deadline).await?;
        let limits = Limits {
            host: host.clone(),
            deadline,
            may_send: to.options.max_sent,
            may_read: to.options.max_received,
        };
        Ok(Found {
            host,
            name,
            addresses,
            limits,
            place,
        })
    }

    /// Waits until the workspace has a connection left. Nothing has left by then.
    async fn place_of(
        &self,
        workspace: WorkspaceId,
        host: &str,
        deadline: Instant,
    ) -> Result<OwnedSemaphorePermit, OutboundError> {
        let end = deadline.min(Instant::now() + self.connecting.min(PATIENCE));
        let places = self.shares.connections(workspace);
        let place = timeout_at(end, places.acquire_owned()).await;
        place.ok().and_then(Result::ok).ok_or_else(|| {
            let log = format!("{host}: the workspace has as many connections open as it may");
            OutboundError::new(Reason::NoPlace, log)
        })
    }

    /// Until when a connection has to stand.
    fn standing_by(&self, limits: &Limits) -> Instant {
        limits.deadline.min(Instant::now() + self.connecting)
    }
}

/// Refuses what can be refused before a name is looked up. Gives back the server. What cannot be read is not repeated,
/// because a person can have typed a password there.
fn check(to: &WireTarget) -> Result<Host, OutboundError> {
    let server = Host::parse(&to.host).map_err(|_| {
        let log = "a connection was asked for to something that is no name of a server";
        OutboundError::new(Reason::RequestNotValid, log)
    })?;
    let host = server.to_string();
    let mut allowed = to.options.allowed_hosts.iter();
    if !allowed.any(|allowed| allowed.covers(&host)) {
        let log = format!("{host}: connections to this server were not granted");
        return Err(OutboundError::new(Reason::HostNotGranted, log));
    }
    if !MAIL_PORTS.contains(&to.port) {
        let log = format!("{host}: port {} is none of a mail server", to.port);
        return Err(OutboundError::new(Reason::PortNotAllowed, log));
    }
    Ok(server)
}

fn address_of(server: &Host) -> Option<std::net::IpAddr> {
    match server {
        Host::Domain(_) => None,
        Host::Ipv4(address) => Some((*address).into()),
        Host::Ipv6(address) => Some((*address).into()),
    }
}

/// What is left of the time and the size of one connection.
struct Limits {
    host: String,
    deadline: Instant,
    may_send: u64,
    may_read: u64,
}

impl Limits {
    /// Counts bytes before any of them leaves.
    fn sending(&mut self, bytes: usize) -> Result<(), OutboundError> {
        self.may_send = self.after(self.may_send, bytes, "sent")?;
        Ok(())
    }

    fn reading(&mut self, bytes: usize) -> Result<(), OutboundError> {
        self.may_read = self.after(self.may_read, bytes, "read")?;
        Ok(())
    }

    fn after(&self, left: u64, bytes: usize, what: &str) -> Result<u64, OutboundError> {
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        left.checked_sub(bytes).ok_or_else(|| {
            let log = format!(
                "{}: more was to be {what} than one connection may",
                self.host
            );
            OutboundError::new(Reason::TooLarge, log)
        })
    }

    /// Waits no longer than the connection may live.
    async fn within<T>(
        &self,
        act: impl Future<Output = io::Result<T>>,
    ) -> Result<T, OutboundError> {
        let host = &self.host;
        let done = timeout_at(self.deadline, act).await;
        let done = done.map_err(|_| {
            let log = format!("{host}: the server took too long");
            OutboundError::new(Reason::TimedOut, log)
        })?;
        done.map_err(|error| {
            let log = format!("{host}: the connection ended: {error}");
            // A socket that closed at its deadline says so.
            let reason = match error.kind() {
                io::ErrorKind::TimedOut => Reason::TimedOut,
                _ => Reason::ConnectionClosed,
            };
            OutboundError::new(reason, log)
        })
    }
}

/// A connection that is encrypted.
struct Encrypted {
    wire: Socket<Box<dyn connection::Wire>>,
    limits: Limits,
}

#[async_trait]
impl Wire for Encrypted {
    async fn send(&mut self, bytes: &[u8]) -> Result<(), OutboundError> {
        self.limits.sending(bytes.len())?;
        let wire = &mut self.wire;
        let sent = async {
            wire.write_all(bytes).await?;
            wire.flush().await
        };
        self.limits.within(sent).await
    }

    async fn receive(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        let mut piece = vec![0; PIECE];
        let read = self.limits.within(self.wire.read(&mut piece)).await?;
        if read == 0 {
            return Ok(None);
        }
        self.limits.reading(read)?;
        piece.truncate(read);
        Ok(Some(piece))
    }
}

/// A connection that is not encrypted yet.
struct Open {
    wire: Socket<TcpStream>,
    name: ServerName<'static>,
    encryption: Arc<ClientConfig>,
    connecting: Duration,
    limits: Limits,
    /// What came and was not asked for yet.
    heard: Vec<u8>,
}

impl Open {
    /// The first whole line of what came, without its end.
    fn line(&mut self) -> Option<String> {
        let end = self.heard.iter().position(|byte| *byte == b'\n')?;
        let line: Vec<u8> = self.heard.drain(..=end).collect();
        let line = String::from_utf8_lossy(&line);
        Some(line.trim_end_matches(['\r', '\n']).to_owned())
    }
}

#[async_trait]
impl PlainWire for Open {
    async fn say(&mut self, line: &str) -> Result<(), OutboundError> {
        let host = &self.limits.host;
        if !may_leave_openly(line) {
            let log =
                format!("{host}: a line that must not leave without encryption was kept back");
            return Err(OutboundError::new(Reason::RequestNotValid, log));
        }
        let line = format!("{line}\r\n");
        self.limits.sending(line.len())?;
        let sent = self.wire.write_all(line.as_bytes());
        self.limits.within(sent).await
    }

    async fn hear(&mut self) -> Result<String, OutboundError> {
        loop {
            if let Some(line) = self.line() {
                return Ok(line);
            }
            if self.heard.len() > LONGEST_LINE {
                let log = format!("{}: a line without an end", self.limits.host);
                return Err(OutboundError::new(Reason::TooLarge, log));
            }
            let read = self.wire.read_buf(&mut self.heard);
            let read = self.limits.within(read).await?;
            self.limits.reading(read)?;
            if read == 0 {
                let log = format!("{}: the server ended the connection", self.limits.host);
                return Err(OutboundError::new(Reason::ConnectionClosed, log));
            }
        }
    }

    async fn encrypt(self: Box<Self>) -> Result<Box<dyn Wire>, OutboundError> {
        let Self {
            wire,
            name,
            encryption,
            connecting,
            limits,
            heard,
        } = *self;
        let host = &limits.host;
        if !heard.is_empty() {
            let log = format!("{host}: more came before the encryption than was asked for");
            return Err(OutboundError::new(Reason::Other, log));
        }
        let (wire, place) = wire.take_out().ok_or_else(|| {
            let log = format!("{host}: the connection was open as long as it may");
            OutboundError::new(Reason::TimedOut, log)
        })?;
        let end = limits.deadline.min(Instant::now() + connecting);
        let encrypted = timeout_at(end, encrypt(host, name, wire, &encryption)).await;
        let encrypted = encrypted.map_err(|_| {
            let log = format!("{host}: the server did not encrypt in time");
            OutboundError::new(Reason::ConnectionTimedOut, log)
        })?;
        let wire = Socket::new(encrypted?, place, limits.deadline);
        Ok(Box::new(Encrypted { wire, limits }))
    }
}

#[async_trait]
impl Wires for Client {
    async fn open(&self, to: WireTarget) -> Result<Box<dyn Wire>, OutboundError> {
        let Found {
            host,
            name,
            addresses,
            limits,
            place,
        } = self.find(&to).await?;
        let end = self.standing_by(&limits);
        let wire = connect_encrypted(&host, &name, &addresses, &self.encryption, end).await?;
        let wire = Socket::new(wire, place, limits.deadline);
        Ok(Box::new(Encrypted { wire, limits }))
    }

    async fn open_plainly(&self, to: WireTarget) -> Result<Box<dyn PlainWire>, OutboundError> {
        let Found {
            host,
            name,
            addresses,
            limits,
            place,
        } = self.find(&to).await?;
        let end = self.standing_by(&limits);
        let wire = connect_openly(&host, &addresses, end).await?;
        Ok(Box::new(Open {
            wire: Socket::new(wire, place, limits.deadline),
            name,
            encryption: Arc::clone(&self.encryption),
            connecting: self.connecting,
            limits,
            heard: Vec::new(),
        }))
    }
}
