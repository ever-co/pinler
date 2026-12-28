// SPDX-License-Identifier: Apache-2.0
//! Tools of our own about email addresses, without any key. `email.precheck` sorts out the addresses that cannot work
//! before anybody pays for a check: a wrong form, a domain that does not exist, a domain that hands out throwaway
//! addresses, the same address twice. A role address such as `info@` is kept and named. No mailbox and no mail server
//! is ever contacted.
//!
//! The words it goes by, the throwaway domains and the role names, are lists of the service's file, so they change
//! without a new build. The files of the tools stand beside the plugin, in `catalog/`.

mod address;
mod precheck;
mod runner;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_tool_runner_api::ToolRunner;

pub use runner::EmailRunner;

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToolsEmail;

#[async_trait]
impl Plugin for ToolsEmail {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.tools.email"),
            "Email tools",
            "Sorts out email addresses that cannot work, by their form and their domain, without contacting any mailbox.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn ToolRunner>()
        .capability(Capability::Http(vec![HostRule::ProjectSite]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn ToolRunner>(move |handle| {
            let outbound = Arc::clone(handle.http()?);
            Ok(Arc::new(EmailRunner::new(outbound)))
        });
    }
}
