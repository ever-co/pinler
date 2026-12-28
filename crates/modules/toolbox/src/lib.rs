// SPDX-License-Identifier: Apache-2.0
//! The toolbox: finds, prices and runs the marketing, sales, people and search tools of the catalog.
//!
//! The module knows no tool by name. The catalog describes jobs, services and tools in files, and the plugins that fill
//! `tool.runner@1` make the calls; the module searches the files, checks the input, asks the runner for the price and
//! keeps what was run.

mod budget_operations;
mod budgets;
mod connection_operations;
mod connections;
mod data;
mod file;
mod job_start;
mod library;
mod migrations;
mod operations;
mod own;
mod own_operations;
mod people;
mod people_operations;
mod person;
mod rates;
mod recipe_operations;
mod recipes;
mod run_operations;
mod runs;
mod search;
mod service;
mod views;

use std::sync::Arc;

use ever_pinler_core::name::{AuditType, ModuleId};
use ever_pinler_db::MigrationSet;
use ever_pinler_events::{AuditDecl, ConsumerDecl, EventDecl};
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::{IntervalTask, JobDecl};
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar, resumed};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_tool_runner_api::ToolRunner;
use ever_pinler_toolbox_api::{RunFinished, ToolboxJobs};

const ID: ModuleId = ModuleId::from_static("toolbox");
/// An owner turned people search on or off.
const PEOPLE_SWITCHED: AuditType = AuditType::from_static("toolbox.people.switched");
/// An owner saved or removed the connection to a service.
const CONNECTION_CHANGED: AuditType = AuditType::from_static("toolbox.connection.changed");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToolboxModule;

impl Module for ToolboxModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Finds, prices and runs tools for marketing, sales, people and search work, with the workspace's own keys or none.";
        Manifest::module(ID, "Toolbox", summary, Version::new(0, 1, 0))
            .uses::<dyn ToolRunner>()
            .provides::<dyn ToolboxJobs>()
            .env(library::setting())
            .env(rates::setting())
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, migrations::declared());
        Some(set)
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        operations::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn ToolboxJobs>(|cx| Arc::new(service::JobsService(cx.clone())));
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![EventDecl::of::<RunFinished>()]
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        vec![
            AuditDecl::new(PEOPLE_SWITCHED, "Turned people search on or off"),
            AuditDecl::new(
                CONNECTION_CHANGED,
                "Saved or removed the connection to a service",
            ),
        ]
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        runs::job::declared()
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        vec![resumed(ID, runs::job::BeginAgain)]
    }

    fn tasks(&self) -> Vec<IntervalTask<ModuleContext>> {
        vec![rates::task()]
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::RunsPlan))
    }
}
