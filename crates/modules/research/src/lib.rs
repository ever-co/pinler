// SPDX-License-Identifier: Apache-2.0
//! The module `research`: runs of the research suppliers a workspace connects, what each run found and advises, the
//! actions made of that advice, briefs, estimates, schedules that repeat a run, and the watchlist of checks a project
//! keeps.
//!
//! A run is checked against its supplier when it is started and again when its job takes it, because a supplier may be
//! switched off or lose its account in between. The job reserves the month's units, asks the supplier once and keeps
//! the answer in the JSON form of the old app, so stored runs, exports and agent tools read the same. Every run that
//! ends sends `research.run.finished.v1`.
//!
//! A completed run is also turned into rows for each answer, cited page, rank and site reading, which the figures of a
//! project and other modules count. Those read the stored research through `research.data@1` and start, record and track
//! runs through `research.runs@1`, and through nothing else.
//!
//! A schedule has one waiting job at its next time. Its turn stores a queued run as a person's run is stored, so the
//! same job collects it, and queues the next turn. Somebody may choose the hour and the day of the week it runs at, which
//! are read on the clock the project has at each turn.

mod actions;
mod alert_kinds;
mod briefs;
mod clock;
mod collect;
mod cost;
mod data;
mod due;
mod estimates;
mod figures;
mod held;
mod http;
mod named_id;
mod packs;
mod research;
mod runs;
mod schedules;
mod series;
mod service;
mod starts;
mod stored;
mod supplier;
mod tables;
mod views;
mod watches;

use std::sync::Arc;

use ever_pinler_core::env::{DeclaredEnv, EnvVar};
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_events::EventDecl;
use ever_pinler_http::ModuleRouter;
use ever_pinler_identity_api::Visitors;
use ever_pinler_jobs::{JobDecl, RetrySchedule};
use ever_pinler_module_api::{AlertDecl, DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_recommendation_rule_api::RecommendationRules;
use ever_pinler_research_api::{Research, RunFinished};
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_usage_api::Usage;

const ID: ModuleId = ModuleId::from_static("research");

/// The longest a run asks its supplier. A run past it is not asked again.
const RUN_LIMIT: std::time::Duration = std::time::Duration::from_hours(1);

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct ResearchModule;

impl Module for ResearchModule {
    fn id(&self) -> ModuleId {
        ID
    }

    /// Without the module that counts the month nothing starts, so a limit of the operator is never passed over.
    fn manifest(&self) -> Manifest {
        let summary = "Runs of the research suppliers this workspace connects, with what each one found and advises, briefs, estimates, schedules and the watchlist.";
        Manifest::module(ID, "Research", summary, Version::new(0, 1, 0))
            .requires::<dyn Projects>()
            .requires::<dyn Usage>()
            .uses::<dyn ResearchProvider>()
            .uses::<dyn RecommendationRules>()
            .uses::<dyn Visitors>()
            .provides::<dyn ResearchData>()
            .provides::<dyn Research>()
            .env(EnvVar::optional(
                packs::SETTING,
                "Files with more research packs: absolute paths, separated by commas.",
            ))
    }

    /// A file of the operator that holds no pack stops the start and says why.
    fn settings_problems(&self, env: &DeclaredEnv) -> Vec<String> {
        packs::all(env).err().into_iter().collect()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, tables::migrations, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::ResearchPlan))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn ResearchData>(|cx| Arc::new(stored::StoredResearch(cx.clone())));
        registrar.provide::<dyn Research>(|cx| Arc::new(research::ResearchService(cx.clone())));
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![EventDecl::of::<RunFinished>()]
    }

    fn alerts(&self) -> Vec<AlertDecl> {
        alert_kinds::declared()
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        let collect = JobDecl::new(collect::COLLECT, collect::Collect::default())
            .retry(RetrySchedule::NEVER)
            .limit(RUN_LIMIT)
            .spends_money();
        vec![collect, due::declared()]
    }
}
