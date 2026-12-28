// SPDX-License-Identifier: Apache-2.0
//! How a connection comes to stand: to exactly the address that was checked, with the certificate the name asks for.
//! Until it stands nothing has left, so every failure here may be tried again.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};

use ever_pinler_plugin_api::outbound::{OutboundError, Reason};
use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use url::{Host, Url};

use crate::certificates;

pub(crate) trait Wire: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Wire for T {}

/// Connects for one request.
pub(crate) async fn connect(
    url: &Url,
    addresses: &[SocketAddr],
    encryption: &Arc<ClientConfig>,
    end: Instant,
) -> Result<Box<dyn Wire>, OutboundError> {
    let host = url.host_str().unwrap_or_default();
    if url.scheme() == "http" {
        let open = connect_openly(host, addresses, end).await?;
        return Ok(Box::new(open));
    }
    let name = url.host().and_then(|name| name_of(&name));
    let name = name.ok_or_else(|| no_name(host))?;
    connect_encrypted(host, &name, addresses, encryption, end).await
}

/// Connects without encryption.
pub(crate) async fn connect_openly(
    host: &str,
    addresses: &[SocketAddr],
    end: Instant,
) -> Result<TcpStream, OutboundError> {
    let reach = |address| reach(host, address);
    first_that_answers(host, addresses, end, reach).await
}

/// Connects and encrypts, before anything of the caller is sent.
pub(crate) async fn connect_encrypted(
    host: &str,
    name: &ServerName<'static>,
    addresses: &[SocketAddr],
    encryption: &Arc<ClientConfig>,
    end: Instant,
) -> Result<Box<dyn Wire>, OutboundError> {
    let reach = |address| async move {
        let wire = reach(host, address).await?;
        encrypt(host, name.clone(), wire, encryption).await
    };
    first_that_answers(host, addresses, end, reach).await
}

/// Connects to the first of these addresses that answers. They share the time, so one that is silent leaves enough for the
/// next. A server whose certificate is not believed was reached, so no other address is asked.
async fn first_that_answers<T, F>(
    host: &str,
    addresses: &[SocketAddr],
    end: Instant,
    reach: impl Fn(SocketAddr) -> F,
) -> Result<T, OutboundError>
where
    F: Future<Output = Result<T, OutboundError>>,
{
    let mut failure = OutboundError::new(Reason::NameNotFound, format!("{host} has no address"));
    let count = u32::try_from(addresses.len()).unwrap_or(u32::MAX);
    for (untried, address) in (1..=count).rev().zip(addresses) {
        let left = end.saturating_duration_since(Instant::now());
        let share = left / untried;
        let connected = timeout(share, reach(*address)).await;
        failure = match connected {
            Ok(Ok(wire)) => return Ok(wire),
            Ok(Err(error)) if error.reason == Reason::ConnectionRefused => error,
            Ok(Err(error)) => return Err(error),
            Err(_) => {
                let log = format!("{host}: The site did not answer in time.");
                OutboundError::new(Reason::ConnectionTimedOut, log)
            }
        };
        tracing::debug!(host, %address, reason = ?failure.reason, "an address did not answer");
    }
    Err(failure)
}

/// Connects to exactly this address, whatever its name leads to by now.
async fn reach(host: &str, address: SocketAddr) -> Result<TcpStream, OutboundError> {
    let refused = |error: &io::Error| {
        OutboundError::new(Reason::ConnectionRefused, format!("{host}: {error}"))
    };
    let wire = TcpStream::connect(address).await;
    let wire = wire.map_err(|error| refused(&error))?;
    wire.set_nodelay(true).map_err(|error| refused(&error))?;
    Ok(wire)
}

/// Encrypts a connection that stands, and checks the certificate against the name.
pub(crate) async fn encrypt(
    host: &str,
    name: ServerName<'static>,
    wire: TcpStream,
    encryption: &Arc<ClientConfig>,
) -> Result<Box<dyn Wire>, OutboundError> {
    let connector = TlsConnector::from(encryption.clone());
    let encrypted = connector.connect(name, wire).await;
    let encrypted = encrypted.map_err(|error| {
        let inner = error.get_ref().and_then(|inner| inner.downcast_ref());
        let reason = inner.and_then(certificates::reason);
        let reason = reason.unwrap_or(Reason::ConnectionRefused);
        OutboundError::new(reason, format!("{host}: {error}"))
    })?;
    Ok(Box::new(Abrupt(encrypted)))
}

/// What the certificate of a server has to be for.
pub(crate) fn name_of(host: &Host<impl AsRef<str>>) -> Option<ServerName<'static>> {
    match host {
        Host::Domain(name) => {
            let name = name.as_ref().trim_end_matches('.').to_owned();
            ServerName::try_from(name).ok()
        }
        Host::Ipv4(address) => Some(ServerName::IpAddress((*address).into())),
        Host::Ipv6(address) => Some(ServerName::IpAddress((*address).into())),
    }
}

pub(crate) fn no_name(host: &str) -> OutboundError {
    let log = format!("{host}: no certificate can be for this name");
    OutboundError::new(Reason::CertificateForAnotherName, log)
}

/// Many servers end an encrypted connection without saying so. An answer that announced its length shows what is missing;
/// for the others this is the usual end.
struct Abrupt(TlsStream<TcpStream>);

impl AsyncRead for Abrupt {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let read = ready!(Pin::new(&mut self.0).poll_read(context, buffer));
        Poll::Ready(read.or_else(|error| match error.kind() {
            io::ErrorKind::UnexpectedEof => Ok(()),
            _ => Err(error),
        }))
    }
}

impl AsyncWrite for Abrupt {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(context)
    }
}
