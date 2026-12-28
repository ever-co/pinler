// SPDX-License-Identifier: Apache-2.0
//! A site is yours when you can write a record for its domain.
//!
//! The owner adds a text record to the host name of the project, `pinler-site-verification=<token>`. The check asks the
//! name servers of the installation for the text records of that very name and looks for the value among them, as it is
//! written: a record of a name above or below proves nothing.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::name::PluginId;
use ever_pinler_ownership_proof_api::{Claim, Marker, NAME, OwnershipProof, Proof, ProofToken};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::Reason;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct OwnershipDns;

#[async_trait]
impl Plugin for OwnershipDns {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.ownership.dns"),
            "Proof by a DNS record",
            "Finds out that a site is yours by a text record of its domain.",
            Version::new(0, 1, 0),
        )
        .always_on()
        .provides::<dyn OwnershipProof>()
        .capability(Capability::Http(vec![HostRule::ProjectSite]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn OwnershipProof>(|host| Ok(Arc::new(DnsProof(host))));
    }
}

fn record(token: &ProofToken) -> String {
    format!("{NAME}={token}")
}

struct DnsProof(HostHandle);

#[async_trait]
impl OwnershipProof for DnsProof {
    async fn instructions(&self, _: &Call, token: ProofToken) -> Answer<Marker> {
        let value = record(&token);
        Ok(Marker::Record { value })
    }

    async fn check(&self, _: &Call, Claim { host, token }: Claim) -> Answer<Proof> {
        let wanted = record(&token);
        let records = match self.0.http()?.text_records(&host).await {
            Ok(records) => records,
            Err(error) if error.reason == Reason::NameNotFound => Vec::new(),
            Err(error) if error.reason == Reason::HostNotGranted => return Err(error.into()),
            Err(_) => {
                let why = format!("DNS did not answer for {host}. Try again in a few minutes.");
                return Ok(Proof::not_looked(why));
            }
        };
        if records.is_empty() {
            return Ok(Proof::missing(format!("{host} has no TXT record yet.")));
        }
        if records.contains(&wanted) {
            return Ok(Proof::Proven);
        }
        let why = format!(
            "The TXT records of {host} do not include {wanted} yet. DNS changes can take an hour."
        );
        Ok(Proof::missing(why))
    }
}
