// SPDX-License-Identifier: Apache-2.0
//! What the tests of a plugin that publishes share: the recorded requests of the first release, and a made-up site for
//! the suite of the contract. Only tests turn it on.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "a test stops at the first request that is not the old one"
)]

mod bench;
mod replay;

use std::collections::HashMap;
use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::env::Env;
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_publish_target_api::{PRIVATE_HOSTS, PublishTarget};
use ever_pinler_test_utils::TEST_NOW;

pub use bench::{MadeUpSite, PICTURE, SITE, SiteBench};
pub use replay::replay;

/// The host of a plugin, on the clock of [`TEST_NOW`]. Without an account it has no field at all.
#[must_use]
pub fn host(
    plugin: &dyn Plugin,
    account: Option<Credentials>,
    private_hosts: bool,
    outbound: Arc<dyn Outbound>,
) -> HostHandle {
    let manifest = plugin.manifest();
    let mut set = HashMap::new();
    if private_hosts {
        set.insert(PRIVATE_HOSTS.to_owned(), "true".to_owned());
    }
    let env = Env::from_source(set).declared(&manifest.env);
    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let mut host = HostHandle::builder(manifest.id, clock)
        .env(env.expect("the declared variables"))
        .outbound(outbound);
    if let Some(account) = account {
        host = host.credentials(account);
    }
    host.build()
}

/// The plugin, built for this host.
#[must_use]
pub fn target(plugin: &dyn Plugin, host: HostHandle) -> Arc<dyn PublishTarget> {
    let mut registrar = Registrar::default();
    plugin.register(&mut registrar);
    let registrations = registrar.into_registrations();
    let built = (registrations[0].factory)(host).expect("the plugin is built");
    built.get::<dyn PublishTarget>().expect("a target")
}
