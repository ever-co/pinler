// SPDX-License-Identifier: Apache-2.0
//! The chat: a person asks, and a model does the work with the tools of Pinler, in the person's own rights.
//!
//! The module keeps the conversations of each person and writes the answers. The model is the first one the workspace
//! connected (`model.chat@1`); the tools are those of the tool server, given to the module by the server for each request
//! (`AgentToolsSlot`), so a step is checked, limited and recorded like any call of an agent. A step that may cost money,
//! or change what cannot be brought back, waits for the person's yes.

mod data;
mod links;
mod migrations;
mod model;
mod operations;
mod panel;
mod store;
mod tables;
mod turn;
mod views;

use std::sync::Arc;

use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_http::ModuleRouter;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;

const ID: ModuleId = ModuleId::from_static("chat");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChatModule;

impl Module for ChatModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Ask in plain words, and a model does the work with the tools of Pinler, asking first before anything that costs money.";
        Manifest::module(ID, "Chat", summary, Version::new(0, 1, 0)).uses::<dyn ModelChat>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        operations::router()
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::ChatPlan))
    }
}

#[cfg(test)]
mod tests;
