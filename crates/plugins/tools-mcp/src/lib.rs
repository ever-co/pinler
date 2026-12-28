// SPDX-License-Identifier: Apache-2.0
//! Runs the tools a workspace describes on its own tool server, over the streamable HTTP of the Model Context Protocol.
//!
//! The file of the service names the address of the server as its `origin`, and each tool names the tool of the server
//! it calls (`request: { call: <name> }`). A run greets the server, then asks it to run that tool with the input as it is,
//! and reads the result with the rules of the tool file like any other answer. Every call goes through the guarded
//! client of the host, to that origin only, and never follows an answer elsewhere.

mod runner;
mod session;

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_tool_runner_api::ToolRunner;

pub use runner::McpRunner;

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToolsMcp;

#[async_trait]
impl Plugin for ToolsMcp {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.tools.mcp"),
            "Tool servers",
            "Runs the tools a workspace describes on its own tool server, inside the address of its service.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn ToolRunner>()
        .capability(Capability::Http(vec![HostRule::ProjectSite]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn ToolRunner>(move |handle| {
            let outbound = Arc::clone(handle.http()?);
            Ok(Arc::new(McpRunner::new(outbound, BTreeMap::new())))
        });
    }
}
