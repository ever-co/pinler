// SPDX-License-Identifier: Apache-2.0
//! How the projects of a workspace are found: clicks, impressions and positions in search, how often answers name them
//! and who shares those answers, and where their keywords stand. One project day by day, or all of them side by side.
//!
//! The module keeps nothing of its own. It asks the modules that measure, `site-data.figures@1`, `visibility.named@1`
//! and `research.data@1`, and each of them may be missing: its figures are then empty, never 0, and the rest of the
//! answer stands.

mod days;
mod http;
mod sources;
mod views;

#[cfg(test)]
mod tests;

use ever_pinler_core::name::ModuleId;
use ever_pinler_http::ModuleRouter;
use ever_pinler_module_api::{Module, ModuleContext};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_projects_api::Projects;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_site_data_api::figures::SiteDataFigures;
use ever_pinler_visibility_api::NamedInAnswers;

const ID: ModuleId = ModuleId::from_static("overview");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct OverviewModule;

impl Module for OverviewModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary =
            "How each project is found: search, answers and keyword positions, side by side.";
        let zone = Field::text(days::SETTING, "Time zone")
            .placeholder("Europe/Sofia")
            .default(days::UTC)
            .help("The overview counts answers and keyword positions in the days of this time zone. Search data keeps the days of its source. A name nobody knows counts as UTC; the overview says which zone it uses.");
        Manifest::module(ID, "Overview", summary, Version::new(0, 1, 0))
            .requires::<dyn Projects>()
            .uses::<dyn SiteDataFigures>()
            .uses::<dyn NamedInAnswers>()
            .uses::<dyn ResearchData>()
            .settings(vec![zone])
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }
}
