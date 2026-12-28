// SPDX-License-Identifier: Apache-2.0
//! The free tools: checks of texts and pages that anyone can run without an account, from the website, from the API and
//! as tools of an agent.
//!
//! Nothing about a caller is stored. Each class of check has a limit for one caller and one for all of them together, and
//! the counts live in the memory of this process under a digest of the caller. Only the calls that spend the operator's
//! money are counted in the database too, one number a day for the whole installation. The checks themselves are
//! libraries; this module says who may run them, how often, and what they answer.

mod caller;
mod daily;
mod http;
mod ideas;
mod keyword_supplier;
mod limits;
mod model;
mod settings;

use std::sync::Arc;

use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_http::ModuleRouter;
use ever_pinler_module_api::{Module, ModuleContext};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_research_provider_api::ResearchProvider;

use crate::limits::Limits;

const ID: ModuleId = ModuleId::from_static("public-tools");

/// The module.
#[derive(Debug, Clone, Default)]
pub struct PublicToolsModule {
    limits: Arc<Limits>,
}

impl Module for PublicToolsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Checks of texts and pages that anyone can run without an account.";
        let manifest = Manifest::module(ID, "Free tools", summary, Version::new(0, 1, 0))
            .uses::<dyn ResearchProvider>();
        settings::variables()
            .into_iter()
            .fold(manifest, Manifest::env)
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let tables = daily::declared();
        Some(MigrationSet::of_module(&ID, daily::migrations, tables))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router(&self.limits)
    }
}
