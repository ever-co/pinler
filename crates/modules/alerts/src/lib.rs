// SPDX-License-Identifier: Apache-2.0
//! Alerts: a project picks the kinds it wants to hear about and where, an event of that kind leaves an alert in the
//! project's inbox, and a person reads it there.
//!
//! The kinds come from the modules of the build: each declares its own with [`Module::alerts`], and the host hands them
//! all to [`AlertsModule::new`]. This module never names another module; it knows a kind by its declaration only. The
//! one kind it reads more of is `rank-changed`, whose alert compares the place of a run with the run before it.
//!
//! An alert for a channel outside of Pinler waits in the inbox's table until the job `deliver` hands it to the plugin of
//! that channel. The operator lists the channels and grants them to workspaces with the two variables of the old server.

mod channels;
mod data;
mod deliver;
mod domain;
mod http;
mod migrations;
mod raise;
mod rules;
mod service;
mod settings;
mod tables;

use std::sync::Arc;

use ever_pinler_alert_sink_api::AlertSink;
use ever_pinler_alerts_api::AlertRules;
use ever_pinler_core::async_trait;
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_events::ConsumerDecl;
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::JobDecl;
use ever_pinler_module_api::{AlertKinds, DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_research_api::Research;

const ID: ModuleId = ModuleId::from_static("alerts");

/// The module, with the kinds of alert of the build.
#[derive(Debug, Clone)]
pub struct AlertsModule {
    kinds: Arc<AlertKinds>,
}

impl AlertsModule {
    /// The module for these kinds: what the modules of the build declare, as the registry gathers them.
    #[must_use]
    pub fn new(kinds: AlertKinds) -> Self {
        Self {
            kinds: Arc::new(kinds),
        }
    }
}

#[async_trait]
impl Module for AlertsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Rules that say what a project hears about, and the inbox where its alerts wait to be read.";
        let manifest = Manifest::module(ID, "Alerts", summary, Version::new(0, 1, 0))
            .uses::<dyn Projects>()
            .uses::<dyn Research>()
            .uses::<dyn AlertSink>()
            .provides::<dyn AlertRules>();
        settings::variables()
            .into_iter()
            .fold(manifest, Manifest::env)
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::AlertsPlan))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router(&self.kinds)
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        raise::consumers(&self.kinds)
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![deliver::declared()]
    }

    fn settings_problems(&self, env: &DeclaredEnv) -> Vec<String> {
        settings::Settings::of(env).err().unwrap_or_default()
    }

    async fn start_problems(&self, cx: &ModuleContext) -> Vec<String> {
        channels::start_problems(cx).await
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn AlertRules>(|cx| Arc::new(service::RulesService(cx.clone())));
    }
}
