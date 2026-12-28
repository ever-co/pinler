// SPDX-License-Identifier: Apache-2.0
//! The texts a project sends again and again: a confirmation, one e-mail to many, a step of a series, a letter.
//!
//! A template has a draft in each of its languages, which people change, and saved versions, which nobody changes. Only a
//! version a person said yes to is sent. The database refuses this server every change of a version and of a yes, and keeps
//! every version somebody said yes to, so no part of the program can get around that.
//!
//! Only this module reads its tables.

mod access;
mod aside;
mod checks;
mod data;
mod fields;
mod http;
mod items;
mod migrations;
mod tables;
mod texts;
mod turn;
mod versions;

use std::sync::Arc;

use ever_pinler_core::access::PermissionDecl;
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_events::EventDecl;
use ever_pinler_http::ModuleRouter;
use ever_pinler_identity_api::People;
use ever_pinler_jobs::JobDecl;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, TurnDecl};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_templates_api::TemplateApproved;
use ever_pinler_turns_api::TurnsList;

const ID: ModuleId = ModuleId::from_static("templates");

/// The module, as the composition adds it.
#[derive(Debug, Clone, Copy, Default)]
pub struct TemplatesModule;

impl Module for TemplatesModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Keeps the texts of e-mails and letters: their drafts, their versions and who approved them.";
        Manifest::module(ID, "Templates", summary, Version::new(0, 1, 0))
            .uses::<dyn Projects>()
            .uses::<dyn People>()
            .uses::<dyn TurnsList>()
            .env(versions::room::variable())
    }

    fn settings_problems(&self, env: &DeclaredEnv) -> Vec<String> {
        versions::room::problem(env).into_iter().collect()
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn permissions(&self) -> Vec<PermissionDecl> {
        access::permissions()
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![EventDecl::of::<TemplateApproved>()]
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![checks::links::declared()]
    }

    fn turns(&self) -> Vec<TurnDecl> {
        turn::declared()
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::TemplatesPlan))
    }
}
