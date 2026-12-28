// SPDX-License-Identifier: Apache-2.0
//! Directory and launch-site submissions: the product profile of a project, the catalog of destinations, and the
//! entries a person approves for them.
//!
//! The destinations come from the catalog that `PINLER_CATALOG` names, and from the playbooks of the operator that
//! `PINLER_DESTINATION_FILES` lists. A person sends every web form: Pinler prepares the entry, fills what it may and
//! hands it over. Other modules read the profile through `submissions.profiles@1` and never read these tables.

mod alert_kinds;
mod approval;
mod badge_image;
mod build;
mod campaigns;
mod catalogue;
mod checks;
mod cited_pages;
mod connection;
mod data;
mod demo;
mod discovery;
mod entries;
mod entry_views;
mod following;
mod http;
mod link_back;
mod links;
mod listed_page;
mod local;
mod migrations;
mod operators;
mod outside;
mod press;
mod profiles;
mod ranking;
mod read;
mod readiness;
mod refusals;
mod report;
mod resume;
mod schedule;
mod send_job;
mod sending;
mod service;
mod suggest;
mod summary;
mod tables;
mod terms;
mod views;
mod ways;
mod weekly;

use std::sync::Arc;

use ever_pinler_alerts_api::AlertRules;
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_destination_api::DestinationMethod;
use ever_pinler_events::ConsumerDecl;
use ever_pinler_http::{ModuleRouter, PublicPages};
use ever_pinler_jobs::{IntervalTask, JobDecl};
use ever_pinler_mentions_api::Mentions;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::{
    AlertDecl, DataPlan, Module, ModuleContext, ServiceRegistrar, resumed,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_public_links_api::PublicLinks;
use ever_pinler_research_api::Research;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_source_control_api::SourceControl;
use ever_pinler_submissions_api::Submissions;

const ID: ModuleId = ModuleId::from_static("submissions");

/// The module, as the composition adds it.
#[derive(Debug, Clone, Copy, Default)]
pub struct SubmissionsModule;

impl Module for SubmissionsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Lists, registries, directories and launch sites for a product: the entry is prepared from its profile, and a person approves and sends it.";
        let manifest = Manifest::module(ID, "Submissions", summary, Version::new(0, 1, 0))
            .uses::<dyn Projects>()
            .uses::<dyn DestinationMethod>()
            .uses::<dyn SourceControl>()
            .uses::<dyn ModelChat>()
            .uses::<dyn Research>()
            .uses::<dyn ResearchData>()
            .uses::<dyn AlertRules>()
            .uses::<dyn Mentions>()
            .provides::<dyn Submissions>()
            .provides::<dyn PublicLinks>();
        catalogue::settings()
            .into_iter()
            .fold(manifest, Manifest::env)
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::SubmissionsPlan))
    }

    fn alerts(&self) -> Vec<AlertDecl> {
        alert_kinds::declared()
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn pages(&self) -> PublicPages<ModuleContext> {
        http::pages()
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![
            schedule::declared(),
            send_job::declared(),
            discovery::declared(),
            link_back::declared(),
            weekly::declared(),
            demo::declared(),
        ]
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        vec![resumed(ID, resume::BeginAgain)]
    }

    fn tasks(&self) -> Vec<IntervalTask<ModuleContext>> {
        vec![weekly::task()]
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar
            .provide::<dyn Submissions>(|cx| Arc::new(service::SubmissionsService(cx.clone())));
        registrar.provide::<dyn PublicLinks>(|cx| Arc::new(links::SubmissionLinks(cx.clone())));
    }
}
