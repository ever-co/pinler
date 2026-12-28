// SPDX-License-Identifier: Apache-2.0
//! A sign-in provider in memory, for tests of everything that happens around a provider.
//!
//! The whole other server is [`FakeProvider::visit`]: a test says who signs in there and gets the code the browser comes
//! back with. Nobody can sign in without a test, so the plugin opens nothing in a build that has it.

mod provider;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_identity_provider_api::IdentityProvider;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

pub use provider::{CLIENT_ID, FakeAccount, FakeProvider, ISSUER};

/// The plugin around a [`FakeProvider`].
#[derive(Debug, Clone, Default)]
pub struct IdentityFake(pub FakeProvider);

#[async_trait]
impl Plugin for IdentityFake {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.identity.fake"),
            "Made-up accounts",
            "Signs made-up people in, for tests.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn IdentityProvider>()
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let provider = self.0.clone();
        registrar.provide::<dyn IdentityProvider>(move |_| Ok(Arc::new(provider.clone())));
    }
}
