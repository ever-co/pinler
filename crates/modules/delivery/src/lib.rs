// SPDX-License-Identifier: Apache-2.0
//! The one way out for mail to the people of a project: who writes, from which domain, and whom nobody writes to.
//!
//! It is always on. A link that ends all mail has to work whatever else is off, so no workspace can switch this module off,
//! and the module `people`, which it asks for, stays on with it. Being on does not mean that it can send: that takes a
//! sender.

mod access;
mod blocks;
mod data;
mod http;
mod migrations;
mod service;
mod tables;

use std::sync::Arc;

use ever_pinler_core::access::ScopeDecl;
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_delivery_api::{AddressLifted, AddressSuppressed, DeliverySuppression};
use ever_pinler_events::{AuditDecl, EventDecl};
use ever_pinler_http::ModuleRouter;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_people_api::Contacts;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Phase};
use ever_pinler_projects_api::Projects;

const ID: ModuleId = ModuleId::from_static("delivery");

/// The module, as the composition adds it.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeliveryModule;

impl Module for DeliveryModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary =
            "Who writes to the people of a project, from which domain, and whom nobody writes to.";
        Manifest::module(ID, "Delivery", summary, Version::new(0, 1, 0))
            .phase(Phase::Preview)
            .always_on()
            .provides::<dyn DeliverySuppression>()
            .requires::<dyn Contacts>()
            .requires::<dyn Projects>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn scopes(&self) -> Vec<ScopeDecl> {
        access::scopes()
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn DeliverySuppression>(|cx| {
            Arc::new(service::SuppressionService(cx.clone()))
        });
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![
            EventDecl::of::<AddressSuppressed>(),
            EventDecl::of::<AddressLifted>(),
        ]
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        access::audit_entries()
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::DeliveryPlan))
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_module_api::module_problems;

    use super::*;

    #[test]
    fn the_module_fits_together() {
        let found = module_problems(&DeliveryModule, &Version::new(0, 1, 0));
        assert_eq!(found, Vec::<String>::new());
        assert!(DeliveryModule.manifest().always_on);
    }
}
