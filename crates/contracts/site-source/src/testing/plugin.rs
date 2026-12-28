// SPDX-License-Identifier: Apache-2.0
//! A source plugin as the host builds it: for one account, calling out through a client the test chooses, at a fixed
//! time. A plugin's tests run the suite on it over recorded exchanges, so no test calls the service.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Contract;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use time::OffsetDateTime;

use crate::SiteSource;

/// The handle the host gives `plugin` for an account with the fields of `account`, calling out through `outbound`, at
/// `now`.
#[must_use]
pub fn handle<P: Plugin>(
    plugin: &P,
    account: &[(&str, &str)],
    outbound: Arc<dyn Outbound>,
    now: OffsetDateTime,
) -> HostHandle {
    let values: BTreeMap<String, Secret> = account
        .iter()
        .map(|(name, value)| ((*name).to_owned(), Secret::new(*value)))
        .collect();
    HostHandle::builder(plugin.manifest().id, Arc::new(FixedClock::at(now)))
        .credentials(Credentials::new(values))
        .outbound(outbound)
        .build()
}

/// The source `plugin` registers, built with `host` as the host builds it for one use.
///
/// # Panics
///
/// When the plugin registers no source, or its source cannot be built: a test helper
/// fails the test that calls it.
#[must_use]
pub fn source_of<P: Plugin>(plugin: &P, host: HostHandle) -> Arc<dyn SiteSource> {
    let mut registrar = Registrar::default();
    plugin.register(&mut registrar);
    let registrations = registrar.into_registrations();
    let mut registrations = registrations.iter();
    let registration = registrations
        .find(|one| one.contract == <dyn SiteSource as Contract>::CONTRACT)
        .expect("the plugin registers a source");
    let built = (registration.factory)(host).expect("the source is built");
    built
        .get::<dyn SiteSource>()
        .expect("the registration is a source of site data")
}
