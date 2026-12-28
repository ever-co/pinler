// SPDX-License-Identifier: Apache-2.0
//! Runs any described tool over HTTP, through the guarded client of the host.
//!
//! The files of the service and of the tool say everything: where the call goes, how the credentials go along, how the
//! answer is read and what it costs. Every call stays inside the origins the file of the service names, also when an
//! answer leads elsewhere, so a key never reaches another host. The pace a service asks for holds for the whole
//! installation, and a call above it is refused before it goes out.

mod pace;
mod runner;
mod send;

use std::collections::BTreeMap;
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

pub use pace::Pace;
pub use runner::HttpRunner;

/// The plugin. Its runners share one pace, so the limits of a service hold for the whole installation.
#[derive(Debug, Clone, Default)]
pub struct ToolsHttp {
    pace: Arc<Pace>,
}

#[async_trait]
impl Plugin for ToolsHttp {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.tools.http"),
            "Described tools",
            "Runs the tools of the catalog and of a workspace's own files over HTTP, each inside the origins of its service.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn ToolRunner>()
        .capability(Capability::Http(vec![HostRule::ProjectSite]))
    }

    fn register(&self, registrar: &mut Registrar) {
        let pace = Arc::clone(&self.pace);
        registrar.provide::<dyn ToolRunner>(move |handle| {
            let outbound = Arc::clone(handle.http()?);
            let clock = Arc::new(HandleClock(handle.clone()));
            let runner = HttpRunner::new(outbound, clock, Arc::clone(&pace), BTreeMap::new());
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
