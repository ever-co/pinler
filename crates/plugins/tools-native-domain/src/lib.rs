// SPDX-License-Identifier: Apache-2.0
//! Tools of our own about domains, without any key: who registered a name and when, over the registration data access
//! protocol, and whether a domain is fit to send mail, from its sender records.
//!
//! The registry of a name is found through the public list of which server answers for which ending, kept for a day.
//! Only the registrar, the dates, the states and the name servers are read; whatever a registry says about persons is
//! left out. The files of the tools stand beside the plugin, in `catalog/`.

mod mail;
mod name;
mod registration;
mod runner;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::clock::Clock;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_tool_runner_api::ToolRunner;

pub use registration::Registries;
pub use runner::DomainRunner;

/// The plugin. Its runners share the list of registries.
#[derive(Debug, Clone, Default)]
pub struct ToolsDomain {
    registries: Arc<Registries>,
}

#[async_trait]
impl Plugin for ToolsDomain {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.tools.domain"),
            "Domain tools",
            "Looks up the registration of a domain and checks the records that let it send mail, without any key.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn ToolRunner>()
        .capability(Capability::Http(vec![HostRule::ProjectSite]))
    }

    fn register(&self, registrar: &mut Registrar) {
        let registries = Arc::clone(&self.registries);
        registrar.provide::<dyn ToolRunner>(move |handle| {
            let outbound = Arc::clone(handle.http()?);
            let clock = Arc::new(HandleClock(handle.clone()));
            let runner = DomainRunner::new(outbound, clock, Arc::clone(&registries));
            Ok(Arc::new(runner))
        });
    }
}

/// The time of the host.
struct HandleClock(HostHandle);

impl Clock for HandleClock {
    fn now(&self) -> time::OffsetDateTime {
        self.0.now()
    }
}
