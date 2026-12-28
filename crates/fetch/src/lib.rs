// SPDX-License-Identifier: Apache-2.0
//! The guarded client every call to another server goes through. Its contract is [`Outbound`].
//!
//! Who names an address is not always who runs the server, so an address could lead to a database beside Pinler or to the
//! place where a cloud hands out credentials. For every request, and again for every address an answer leads to, the
//! client checks the host, looks its name up once, checks every address found, and connects to one of exactly those.
//!
//! A private address is reached only for a host that the operator of the server named: `AllowedHost::by_operator`.
//!
//! The same client opens the encrypted connections of mail servers, whose contract is [`Wires`]. They pass the same checks,
//! and a mail server at a private address is reached only when the operator named it too: [`InsideServers`].
//!
//! An error says whether the request may have left. [`Reason::TimedOut`], [`Reason::ConnectionClosed`],
//! [`Reason::TooLarge`] and [`Reason::Other`] mean that it may; every other reason means that nothing was done.

mod address;
mod certificates;
mod client;
mod connection;
mod exchange;
mod inside;
mod lookups;
mod permission;
mod redirect;
mod resolver;
mod settings;
mod shares;
mod socket;
mod test_hosts;
mod wire;

pub use address::AddressKind;
pub use certificates::CertificatesError;
pub use client::Client;
pub use ever_pinler_plugin_api::outbound::{Outbound, OutboundError, Reason};
pub use ever_pinler_plugin_api::wire::Wires;
pub use exchange::PINLER_AGENT;
pub use inside::InsideServers;
pub use resolver::{Resolver, SystemResolver};
pub use settings::FetchSettings;
pub use test_hosts::TestHosts;
