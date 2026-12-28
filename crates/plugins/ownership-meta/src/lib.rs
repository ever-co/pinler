// SPDX-License-Identifier: Apache-2.0
//! A site is yours when you can write into its home page.
//!
//! The owner puts `<meta name="pinler-site-verification" content="<token>">` into the head of the home page. The check
//! reads `https://<host>/` and follows up to three redirects, on the host of the project and the names below it alone:
//! a page of somebody else that a redirect leads to proves nothing.
//!
//! The tag is missing where the home page was read without it, where there is no such page or no such host, and where it
//! leads to somebody else's. In every other case nobody could look, and the check says so.

mod page;
mod tags;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::name::PluginId;
use ever_pinler_ownership_proof_api::{Claim, Marker, NAME, OwnershipProof, Proof, ProofToken};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

use crate::page::{HomePage, NotRead, is_no_page};
pub use crate::tags::ownership_values;

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct OwnershipMeta;

#[async_trait]
impl Plugin for OwnershipMeta {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.ownership.meta"),
            "Proof by a meta tag",
            "Finds out that a site is yours by a tag on its home page.",
            Version::new(0, 1, 0),
        )
        .always_on()
        .provides::<dyn OwnershipProof>()
        .capability(Capability::Http(vec![HostRule::ProjectSite]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn OwnershipProof>(|host| Ok(Arc::new(MetaProof(host))));
    }
}

struct MetaProof(HostHandle);

#[async_trait]
impl OwnershipProof for MetaProof {
    async fn instructions(&self, _: &Call, token: ProofToken) -> Answer<Marker> {
        let html = format!("<meta name=\"{NAME}\" content=\"{token}\">");
        Ok(Marker::Tag { html })
    }

    async fn check(&self, call: &Call, Claim { host, token }: Claim) -> Answer<Proof> {
        let outbound = self.0.http()?;
        let left = call.deadline - self.0.now();
        let page = HomePage::of(&host, left);
        let page = match page.read(outbound.as_ref()).await {
            Ok(page) => page,
            Err(NotRead::NoneThere(why)) => return Ok(Proof::missing(why)),
            Err(NotRead::NoAnswer(why)) => return Ok(Proof::not_looked(why)),
            Err(NotRead::NotGranted(error)) => return Err(error.into()),
        };
        let address = &page.url;
        if page.status != 200 {
            let why = format!("{address} answered {}.", page.status);
            let has_none = is_no_page(page.status);
            return Ok(if has_none {
                Proof::missing(why)
            } else {
                Proof::not_looked(why)
            });
        }
        let values = ownership_values(&page.text());
        if values.iter().any(|value| value == token.as_str()) {
            return Ok(Proof::Proven);
        }
        let why = format!("{address} has no {NAME} meta tag with this project's token.");
        Ok(Proof::missing(why))
    }
}
