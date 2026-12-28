// SPDX-License-Identifier: Apache-2.0
//! The module `reports`: reports of a project made of its classified answers.
//!
//! A report definition names the buckets of answers it takes and whether it groups them by question or by question and
//! engine. Every installation has `answer-topic-gaps`; an operator adds more as JSON files named in
//! `PINLER_REPORT_DEFINITIONS`. A definition holds no code and reads nothing but the classified answers of the one
//! project asked. Other modules read the topic gaps through the contract `reports.project@1`.
//!
//! A person saves a view: the comparison of answers in two windows, or the audit history, with its filters, to open
//! again. The answers stay where they are; the module asks `audits` whether the audits a view selects are there.
//!
//! An agency reads the counts of several clients in one report, as far as each of them approved it. See [`agency`].

mod agency;
mod agents;
mod data;
mod definitions;
mod filters;
mod http;
mod key;
mod query;
mod reading;
mod saved;
mod saved_views;
mod service;
mod source;
mod tables;
mod views;

use std::sync::Arc;

use ever_pinler_audits_api::AuditHistory;
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_http::ModuleRouter;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_public_links_api::PublicLinks;
use ever_pinler_reports_api::Reports;
use ever_pinler_research_data_api::ResearchData;

const ID: ModuleId = ModuleId::from_static("reports");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReportsModule;

impl Module for ReportsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Reports of a project made of its classified answers, each with the evidence behind it, the views of reports people saved, and the reports of an agency over the counts its clients approved.";
        let more = "JSON files of more report definitions, separated by commas. A file that cannot be read or holds no valid definition stops every report.";
        Manifest::module(ID, "Reports", summary, Version::new(0, 1, 0))
            .requires::<dyn Projects>()
            .requires::<dyn ResearchData>()
            .uses::<dyn AuditHistory>()
            .provides::<dyn Reports>()
            .provides::<dyn PublicLinks>()
            .env(EnvVar::optional(definitions::SETTING, more))
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, tables::migrations, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::ReportsPlan))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn Reports>(|cx| Arc::new(service::ReportsService(cx.clone())));
        registrar.provide::<dyn PublicLinks>(|cx| Arc::new(agency::AgencyLinks(cx.clone())));
    }
}
