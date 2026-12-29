// SPDX-License-Identifier: Apache-2.0
//! Daily search, visit and public social figures from the accounts a workspace connected.
//!
//! Search and visit plugins use `site.source@1`. Public profiles use `social.source@1` with a workspace spending limit.
//! The module asks a site source
//! for one day at a time and replaces that day as a whole, so the stored days are always what the source last said.
//! Other modules ask through the service of this module and never read these tables. A workspace can switch the module
//! off: its routes then answer `module_off`, its jobs pass the workspace over, and no source is called.

mod alert_kinds;
mod data;
mod domain;
mod falls;
mod http;
mod import;
mod index;
mod migrations;
mod reach;
mod settings;
mod social;
mod store;
mod tables;

use std::sync::Arc;

use ever_pinler_connections_api::Connections;
use ever_pinler_content_api::ContentPlan;
use ever_pinler_core::access::PermissionDecl;
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_events::{ConsumerDecl, EventDecl};
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::JobDecl;
use ever_pinler_module_api::{
    AlertDecl, DataPlan, Module, ModuleContext, ServiceRegistrar, resumed,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_research_api::Research;
use ever_pinler_site_data_api::figures::SiteDataFigures;
use ever_pinler_site_data_api::{ClicksFell, PageLeftIndex};
use ever_pinler_site_source_api::SiteSource;
use ever_pinler_social_source_api::SocialSource;

const ID: ModuleId = ModuleId::from_static("site-data");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct SiteDataModule;

impl Module for SiteDataModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Daily search, visit and public social figures for your projects.";
        let manifest = Manifest::module(ID, "Site data", summary, Version::new(0, 1, 0))
            .uses::<dyn Projects>()
            .uses::<dyn SiteSource>()
            .uses::<dyn SocialSource>()
            .uses::<dyn Connections>()
            .uses::<dyn Research>()
            .uses::<dyn ContentPlan>()
            .provides::<dyn SiteDataFigures>()
            .settings(settings::fields());
        settings::variables()
            .into_iter()
            .fold(manifest, Manifest::env)
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn permissions(&self) -> Vec<PermissionDecl> {
        http::permissions()
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        let mut jobs = import::declared();
        jobs.push(index::declared());
        jobs.extend(social::jobs::declared());
        jobs
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        vec![resumed(ID, import::BeginAgain)]
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![
            EventDecl::of::<PageLeftIndex>(),
            EventDecl::of::<ClicksFell>(),
        ]
    }

    fn alerts(&self) -> Vec<AlertDecl> {
        alert_kinds::declared()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn SiteDataFigures>(|cx| {
            Arc::new(http::service::SiteDataService(cx.clone()))
        });
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::SiteDataPlan))
    }
}
