// SPDX-License-Identifier: Apache-2.0
//! The module `platform`: what runs here, for the people of a workspace and for agents. An owner switches modules and
//! plugins, saves their settings and connects their accounts.
//!
//! What was switched and saved is kept by the host, so it holds in a build without this module. This module adds the
//! pages' API, the events, the audit entries and the check of what was saved.
//!
//! A secret goes in and never comes out: not in an answer, not in an event, not in an entry, not in a log.

mod agents;
mod change;
mod checks;
mod data;
mod http;
mod views;

use std::sync::Arc;

use ever_pinler_core::name::{AuditType, ModuleId};
use ever_pinler_db::{MigrationSet, TableDecl};
use ever_pinler_events::{AuditDecl, EventDecl};
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::JobDecl;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ToolHandlerDecl};
use ever_pinler_platform_api::{ModuleSwitched, PluginConfigured};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;

const ID: ModuleId = ModuleId::from_static("platform");
const MODULE_SWITCHED: AuditType = AuditType::from_static("platform.module.switched");
const PLUGIN_CONFIGURED: AuditType = AuditType::from_static("platform.plugin.configured");

/// The module. It is always on: without it nobody could switch anything on again.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlatformModule;

impl Module for PlatformModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Shows what runs here and lets you switch it on and off.";
        let version = Version::new(0, 1, 0);
        Manifest::module(ID, "Modules and plugins", summary, version).always_on()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let checks = TableDecl::workspace(checks::TABLE).entity(checks::Entity);
        Some(MigrationSet::of_module(
            &ID,
            checks::migrations,
            vec![checks],
        ))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![checks::job::declared()]
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![
            EventDecl::of::<ModuleSwitched>(),
            EventDecl::of::<PluginConfigured>(),
        ]
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        vec![
            AuditDecl::new(MODULE_SWITCHED, "Switched a module on or off"),
            AuditDecl::new(
                PLUGIN_CONFIGURED,
                "Switched a plugin, or changed its settings or its account",
            ),
        ]
    }

    fn tool_handlers(&self) -> Vec<ToolHandlerDecl> {
        vec![ToolHandlerDecl::new(
            agents::CONNECT_PLUGIN,
            agents::ConnectPlugin,
        )]
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::ChecksPlan))
    }
}
