// SPDX-License-Identifier: Apache-2.0
//! Mails to a mail server over real sockets: the plugin for SMTP, the client that opens the connections of the program, and
//! a server on 127.0.0.1 with a certificate of its own. The server is the one the plugin's own tests have in memory.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod server;
#[path = "../../../plugins/mail-sender-smtp/tests/support/mod.rs"]
mod support;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{CallError, Failure};
use ever_pinler_fetch::{Client, FetchSettings, InsideServers, Resolver, TestHosts};
use ever_pinler_mail_sender_api::testing::{Bench as _, conformance};
use ever_pinler_mail_service::testing::call;
use ever_pinler_plugin_api::outbound::{AllowedHost, OutboundError, Reason};
use ever_pinler_plugin_api::wire::{PlainWire, Wire, WireTarget, Wires};
use ever_pinler_smtp_talk::testing::PlayedServer;
use rustls::pki_types::CertificateDer;

use crate::server::serve;
use crate::support::{HOST, SmtpBench, mail};

const BOTH: [&str; 2] = ["start", "later"];

/// Every name leads to this address.
struct LeadsTo(IpAddr);

#[async_trait]
impl Resolver for LeadsTo {
    async fn addresses(&self, _: &str) -> Result<Vec<IpAddr>, OutboundError> {
        Ok(vec![self.0])
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        Err(OutboundError::new(Reason::NameNotFound, name))
    }
}

/// The client with the grant the host writes for this account.
struct Granted(Client);

impl Granted {
    fn granted(mut to: WireTarget) -> WireTarget {
        to.options.allowed_hosts = vec![AllowedHost {
            name: HOST.to_owned(),
            below: false,
            by_operator: false,
        }];
        to
    }
}

#[async_trait]
impl Wires for Granted {
    async fn open(&self, to: WireTarget) -> Result<Box<dyn Wire>, OutboundError> {
        self.0.open(Self::granted(to)).await
    }

    async fn open_plainly(&self, to: WireTarget) -> Result<Box<dyn PlainWire>, OutboundError> {
        self.0.open_plainly(Self::granted(to)).await
    }
}

/// A client that believes this authority. The mail server stands at `port`, or nowhere but where its name leads.
fn client(trusted: Option<CertificateDer<'static>>, port: Option<u16>) -> Arc<dyn Wires> {
    let site = port.map(|port| format!("{HOST}=127.0.0.1:{port}"));
    let settings = FetchSettings {
        certificates: trusted.into_iter().collect(),
        test_hosts: site.map(|site| site.parse::<TestHosts>().expect("a site")),
        inside: InsideServers::NONE,
        connecting: Duration::from_secs(10),
    };
    let inside = LeadsTo("10.0.0.7".parse().expect("an address"));
    let client = Client::new(settings, Arc::new(inside)).expect("a client");
    Arc::new(Granted(client))
}

/// Sends a mail that does not arrive.
async fn refused(bench: &SmtpBench) -> CallError {
    let sent = bench.sender().send(&call(), mail("k-1")).await;
    let error = sent.expect_err("a server that cannot be used");
    assert_eq!(
        (&*error.code, error.kind),
        ("server_not_usable", Failure::Halt)
    );
    assert!(!error.log.contains(HOST), "{}", error.log);
    assert_eq!(bench.server.logins().len(), 0, "it learns no password");
    assert_eq!(bench.server.received().len(), 0);
    error
}

#[tokio::test]
async fn the_plugin_keeps_the_rules_of_a_mail_service_with_both_encryptions() {
    for encryption in BOTH {
        let server = PlayedServer::default();
        let place = serve(server.clone(), HOST, encryption == "start").await;
        let wires = client(Some(place.authority), Some(place.port));
        conformance::sender(&SmtpBench::new(server, wires, encryption)).await;
    }
}

#[tokio::test]
async fn a_server_nobody_vouches_for_learns_no_password() {
    for encryption in BOTH {
        for (name, is_trusted) in [(HOST, false), ("other.test", true)] {
            let server = PlayedServer::default();
            let place = serve(server.clone(), name, encryption == "start").await;
            let trusted = is_trusted.then_some(place.authority);
            let wires = client(trusted, Some(place.port));
            let error = refused(&SmtpBench::new(server, wires, encryption)).await;
            let sentence = error.person.expect("a sentence");
            assert!(sentence.contains("certificate"), "{name}: {sentence}");
        }
    }
}

#[tokio::test]
async fn a_name_that_leads_into_a_private_network_is_not_followed() {
    for encryption in BOTH {
        let wires = client(None, None);
        let bench = SmtpBench::new(PlayedServer::default(), wires, encryption);
        let sentence = refused(&bench).await.person.expect("a sentence");
        assert!(sentence.contains("private network"), "{sentence}");
    }
}
