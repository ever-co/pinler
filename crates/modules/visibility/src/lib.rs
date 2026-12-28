// SPDX-License-Identifier: Apache-2.0
//! How answer engines speak of a brand: whether they name it, in which place and tone, beside which competitors, and
//! which pages they read.
//!
//! Engines, stored answers and the judge are plugins behind `answer.engine@1`, `answer.history@1` and
//! `visibility.judge@1`; a research provider of `research.provider@1` whose research returns answers serves engines
//! too. Other modules ask through `visibility.figures@1` and never read these tables. A workspace can switch the module
//! off: its routes then answer `module_off`, its jobs pass the workspace over, and no supplier is called.

mod alert_kinds;
mod data;
mod deleting;
mod domain;
mod engines;
mod events;
mod figures_service;
mod following;
mod http;
mod importing;
mod judge_reports;
mod labelling;
mod migrations;
mod named;
mod pausing;
mod planning;
mod reading;
mod reading_pages;
mod research;
mod resume;
mod retiring;
mod route_test;
mod sampling;
mod settings;
mod store;
mod summarising;
mod tables;
mod watching;
mod weekly;

use std::sync::Arc;

use ever_pinler_answer_engine_api::AnswerEngine;
use ever_pinler_answer_history_api::AnswerHistory;
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_events::{AuditDecl, ConsumerDecl, EventDecl};
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::{IntervalTask, JobDecl};
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::{
    AlertDecl, DataPlan, Module, ModuleContext, ServiceRegistrar, resumed,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_research_api::Research;
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_visibility_api::{NamedInAnswers, Visibility};
use ever_pinler_workspaces_api::Memberships;

const ID: ModuleId = ModuleId::from_static("visibility");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct VisibilityModule;

impl Module for VisibilityModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "How answer engines speak of your brand, beside whom, and from which pages.";
        let manifest =
            Manifest::module(ID, "Visibility in answers", summary, Version::new(0, 1, 0))
                .uses::<dyn Projects>()
                .uses::<dyn ModelChat>()
                .uses::<dyn AnswerEngine>()
                .uses::<dyn AnswerHistory>()
                .uses::<dyn Research>()
                .uses::<dyn ResearchProvider>()
                .uses::<dyn Memberships>()
                .provides::<dyn NamedInAnswers>()
                .provides::<dyn Visibility>()
                .settings(settings::fields());
        settings::variables()
            .into_iter()
            .fold(manifest, Manifest::env)
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::VisibilityPlan))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn NamedInAnswers>(|cx| Arc::new(named::NamedService(cx.clone())));
        registrar
            .provide::<dyn Visibility>(|cx| Arc::new(figures_service::FiguresService(cx.clone())));
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![
            research::declared(),
            labelling::declared(),
            planning::declared(),
            sampling::declared(),
            sampling::declared_collect(),
            importing::declared(),
            deleting::declared(),
            reading::declared(),
            reading_pages::declared(),
            summarising::declared(),
            retiring::declared(),
            watching::declared(),
        ]
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        vec![resumed(ID, resume::BeginAgain)]
    }

    fn tasks(&self) -> Vec<IntervalTask<ModuleContext>> {
        vec![route_test::task(), judge_reports::task()]
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![
            EventDecl::of::<events::EngineLate>(),
            EventDecl::of::<events::CeilingReached>(),
            EventDecl::of::<events::AnswersLeaving>(),
            EventDecl::of::<events::VisibilityDropped>(),
            EventDecl::of::<events::ContentGapsFound>(),
            EventDecl::of::<events::CommentAsks>(),
            EventDecl::of::<events::WeekSummed>(),
        ]
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        let [chosen, removed] = retiring::audited();
        vec![deleting::audited(), chosen, removed]
    }

    fn settings_problems(&self, env: &DeclaredEnv) -> Vec<String> {
        let months = settings::operator_months(env).err();
        let reads = settings::operator_page_reads(env).err();
        months.into_iter().chain(reads).collect()
    }

    fn alerts(&self) -> Vec<AlertDecl> {
        alert_kinds::declared()
    }
}
