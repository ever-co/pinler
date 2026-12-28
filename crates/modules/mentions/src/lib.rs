// SPDX-License-Identifier: Apache-2.0
//! Mentions of a product across the web: the questions a buyer asks answer engines, the pages their answers cite, and
//! what each of those pages says of the product. Of the pages worth asking for a mention a person picks some, and each
//! gets a pitch that somebody writes, a person approves word for word, and the person sends. This module sends nothing.
//!
//! The research itself belongs to the module `research`: this module asks it which routes ask a question, to pause or
//! track one, and which pages answers cited. Without it a project keeps its questions, and nothing is asked anywhere.

mod alert_kinds;
mod data;
mod domain;
mod http;
mod migrations;
mod neighbours;
mod page_reader;
mod pitches;
mod placements;
mod prospects;
mod questions;
mod service;
mod settings;
mod tables;
mod threads;
mod writer;

use std::sync::Arc;

use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_events::ConsumerDecl;
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::JobDecl;
use ever_pinler_mentions_api::Mentions;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::{
    AlertDecl, DataPlan, Module, ModuleContext, ServiceRegistrar, resumed,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_research_api::Research;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_submissions_api::Submissions;
use ever_pinler_visibility_api::Visibility;

const ID: ModuleId = ModuleId::from_static("mentions");

/// The module, as the composition adds it.
#[derive(Debug, Clone, Copy, Default)]
pub struct MentionsModule;

impl Module for MentionsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "The questions buyers ask answer engines, the pages their answers cite, and the pitches to the pages worth asking for a mention.";
        Manifest::module(ID, "Mentions", summary, Version::new(0, 1, 0))
            .uses::<dyn Projects>()
            .uses::<dyn Research>()
            .uses::<dyn ResearchData>()
            .uses::<dyn Submissions>()
            .uses::<dyn Visibility>()
            .uses::<dyn ModelChat>()
            .provides::<dyn Mentions>()
            .env(EnvVar::optional(
                placements::CHECK_HOURS,
                "How many hours pass between two reads of a page that carries a mention. 24 when it is not set.",
            ))
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::MentionsPlan))
    }

    fn alerts(&self) -> Vec<AlertDecl> {
        alert_kinds::declared()
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![writer::declared(), placements::declared()]
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        vec![resumed(ID, placements::FollowAgain)]
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn Mentions>(|cx| Arc::new(service::MentionsService(cx.clone())));
    }
}
