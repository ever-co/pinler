// SPDX-License-Identifier: Apache-2.0
//! The projects of a workspace, and the proof that a person runs the site of a project.
//!
//! Other modules ask about projects through the contract `projects-api` and never read these tables.

mod data;
mod demo;
mod migrations;
mod operations;
mod ownership;
mod proof;
mod reference;
mod service;
mod store;
mod tables;
mod views;

use std::sync::Arc;

use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_http::ModuleRouter;
use ever_pinler_identity_api::Visitors;
use ever_pinler_jobs::{IntervalTask, JobDecl};
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_ownership_proof_api::OwnershipProof;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;

use crate::service::ProjectsService;

const ID: ModuleId = ModuleId::from_static("projects");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProjectsModule;

impl Module for ProjectsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "The sites a workspace works on, and the proof that they are its own.";
        Manifest::module(ID, "Projects", summary, Version::new(0, 1, 0))
            .always_on()
            .provides::<dyn Projects>()
            .uses::<dyn OwnershipProof>()
            .uses::<dyn Visitors>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::ProjectsPlan))
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![ownership::again::declared()]
    }

    fn tasks(&self) -> Vec<IntervalTask<ModuleContext>> {
        vec![ownership::again::task()]
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        operations::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn Projects>(|cx| Arc::new(ProjectsService(cx.clone())));
    }
}
