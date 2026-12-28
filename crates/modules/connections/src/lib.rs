// SPDX-License-Identifier: Apache-2.0
//! The module `connections`: the accounts a workspace connects at outside services, the suppliers of research, the
//! answer engines, the writing models, the sources of site data and the code hosts.
//!
//! A key has one home. The host keeps every account sealed, together with whether its plugin is on, so a key saved on
//! the providers page and one saved in Settings are the same key. This module shows them in the shape the old provider
//! list had, saves and removes them through the host, keeps what the last check of each account found, and answers the
//! other modules through `connections.accounts@1`. A secret goes in and never comes out. Which model does which kind of
//! work is `connections.models@1`, in [`models`].

mod accounts;
mod agents;
mod checks;
mod data;
mod http;
mod models;
mod service;

use std::sync::Arc;

use ever_pinler_connections_api::Connections;
use ever_pinler_connections_api::models::Models;
use ever_pinler_core::access::PermissionDecl;
use ever_pinler_core::name::{AuditType, ModuleId};
use ever_pinler_core::principal::Role;
use ever_pinler_db::{MigrationSet, TableDecl};
use ever_pinler_events::AuditDecl;
use ever_pinler_http::ModuleRouter;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar, ToolHandlerDecl};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;

const ID: ModuleId = ModuleId::from_static("connections");
const PROVIDER_CHANGED: AuditType = AuditType::from_static("connections.provider.changed");
const MODELS_CHANGED: AuditType = AuditType::from_static("connections.models.changed");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConnectionsModule;

impl Module for ConnectionsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "The accounts this workspace connects at research suppliers, answer engines, writing models, site data sources and code hosts.";
        Manifest::module(ID, "Connections", summary, Version::new(0, 1, 0))
            .provides::<dyn Connections>()
            .provides::<dyn Models>()
            .uses::<dyn ModelChat>()
            .uses::<dyn Projects>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let checks = TableDecl::workspace(checks::TABLE).entity(checks::Entity);
        let models = TableDecl::workspace(models::table::TABLE).entity(models::table::Entity);
        Some(MigrationSet::of_module(
            &ID,
            checks::migrations,
            vec![checks, models],
        ))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn permissions(&self) -> Vec<PermissionDecl> {
        vec![PermissionDecl {
            name: models::http::PERMISSION,
            title: "Choose which model does what".to_owned(),
            roles: vec![Role::Owner],
        }]
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        let provider = "Turned a provider on or off, or changed or removed its keys";
        vec![
            AuditDecl::new(PROVIDER_CHANGED, provider),
            AuditDecl::new(MODELS_CHANGED, "Chose which model does what"),
        ]
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar
            .provide::<dyn Connections>(|cx| Arc::new(service::ConnectionsService(cx.clone())));
        registrar.provide::<dyn Models>(|cx| Arc::new(models::ModelsService(cx.clone())));
    }

    fn tool_handlers(&self) -> Vec<ToolHandlerDecl> {
        vec![
            ToolHandlerDecl::new(agents::UPDATE_SETTINGS, agents::NoSecrets),
            ToolHandlerDecl::alone(agents::connect_provider(), agents::ConnectProvider),
        ]
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::ChecksPlan))
    }
}
