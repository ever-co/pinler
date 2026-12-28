// SPDX-License-Identifier: Apache-2.0
//! How much of the month a workspace has used. A run of a supplier counted by its calls reserves them here in the
//! transaction that starts it, so two runs started together never pass the limit of the operator between them.
//!
//! Other modules reserve and read through the contract `usage.month@1`.

mod data;
mod http;
mod limits;
mod migrations;
mod months;
mod service;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use ever_pinler_core::env::{DeclaredEnv, EnvVar};
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_http::ModuleRouter;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_usage_api::Usage;

use limits::Limits;

const ID: ModuleId = ModuleId::from_static("usage");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct UsageModule;

impl Module for UsageModule {
    fn id(&self) -> ModuleId {
        ID
    }

    /// Always on: a workspace that could switch it off could switch off its own limit.
    fn manifest(&self) -> Manifest {
        let summary = "Counts the metered runs of a workspace by month, and keeps them under the limit of the operator.";
        let limits = "The most metered units a workspace may use in a calendar month (UTC): a JSON map from the name or the id of a workspace to a number, with `*` for every other one. Without it nothing is limited.";
        Manifest::module(ID, "Usage", summary, Version::new(0, 1, 0))
            .always_on()
            .provides::<dyn Usage>()
            .env(EnvVar::optional(limits::SETTING, limits))
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, months::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::UsagePlan))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn settings_problems(&self, env: &DeclaredEnv) -> Vec<String> {
        Limits::of(env).err().into_iter().collect()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn Usage>(|cx| Arc::new(service::UsageService(cx.clone())));
    }
}
