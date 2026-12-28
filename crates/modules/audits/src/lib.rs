// SPDX-License-Identifier: Apache-2.0
//! The module `audits`: crawls the site of a project, finds its problems with the rules of the plugins that are on, and
//! follows its health from one crawl to the next.
//!
//! A crawl runs as rounds of a few pages, each written with what is left to read, so it goes on after a restart and a
//! person can pause, resume or stop it. When it ends, the rules that compare pages run, every issue is compared with the
//! crawl before (new, open, fixed), the health is counted by a public formula, and the event `audits.crawl.ended.v1`
//! says so.

mod agents;
mod compare;
mod crawls;
mod data;
mod finish;
mod fix;
mod health;
mod history;
mod http;
mod ideas;
mod old_query;
mod round;
mod service;
mod store;
mod tables;
mod views;

use std::sync::Arc;

use ever_pinler_audit_rule_api::AuditRules;
use ever_pinler_audits_api::{AuditHistory, CrawlEnded};
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_events::EventDecl;
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::JobDecl;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;

const ID: ModuleId = ModuleId::from_static("audits");
/// How the crawler names itself to every site: the product, a version and where to read about it.
const CRAWLER_NAME: &str =
    "Mozilla/5.0 (compatible; EverPinler/0.1; +https://docs.pinler.com/crawler)";
/// The name the rules for crawlers of a site may give it.
const ROBOTS_NAME: &str = "EverPinler";

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuditsModule;

impl Module for AuditsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Crawls the site of a project, finds its problems and says how to fix each.";
        Manifest::module(ID, "Site audit", summary, Version::new(0, 1, 0))
            .requires::<dyn Projects>()
            .provides::<dyn AuditHistory>()
            .extensible_by::<dyn AuditRules>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, tables::migrations, tables::declared());
        Some(set)
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn AuditHistory>(|cx| Arc::new(service::HistoryService(cx.clone())));
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![round::declared()]
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![EventDecl::of::<CrawlEnded>()]
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::CrawlsPlan))
    }
}
