// SPDX-License-Identifier: Apache-2.0
//! The people a workspace knows or may write to. A workspace has one id for each address and each login, and nothing
//! readable beside it. The address, the details and where they come from belong to the project that learned them, and no
//! project can tell what another one knows.
//!
//! The module `delivery` does not work without this one, so it stays on wherever that one runs. By itself it can be
//! switched off, and then whoever asks for people hears that the part is off.

mod access;
mod companies;
mod data;
mod facts;
mod http;
mod jobs;
mod known;
mod leave;
mod migrations;
mod or_nothing;
mod paging;
mod people;
mod same;
mod service;
mod tables;

use std::sync::Arc;

use ever_pinler_core::access::{PermissionDecl, ScopeDecl};
use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_delivery_api::DeliverySuppression;
use ever_pinler_events::{AuditDecl, EventDecl};
use ever_pinler_http::ModuleRouter;
use ever_pinler_jobs::{IntervalTask, JobDecl};
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_people_api::{
    Companies, ContactCreated, ContactMerged, ContactParted, ContactUpdated, Contacts, Facts,
    PersonField, TagAdded,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;

use crate::companies::service::CompaniesService;

const ID: ModuleId = ModuleId::from_static("people");

/// The module, as the composition adds it.
#[derive(Debug, Clone, Copy, Default)]
pub struct PeopleModule;

impl Module for PeopleModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "The people a project knows or may write to, what it knows about them, and where that comes from.";
        Manifest::module(ID, "People", summary, Version::new(0, 1, 0))
            .provides::<dyn Contacts>()
            .provides::<dyn Facts>()
            .provides::<dyn Companies>()
            .uses::<dyn DeliverySuppression>()
            .declares::<PersonField>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn permissions(&self) -> Vec<PermissionDecl> {
        access::permissions()
    }

    fn scopes(&self) -> Vec<ScopeDecl> {
        access::scopes()
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        http::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn Contacts>(|cx| Arc::new(service::ContactsService(cx.clone())));
        registrar.provide::<dyn Facts>(|cx| Arc::new(service::FactsService(cx.clone())));
        registrar.provide::<dyn Companies>(|cx| Arc::new(CompaniesService(cx.clone())));
        let of_people = people::details::declared().into_iter();
        for field in of_people.chain(companies::facts::declared()) {
            registrar.says(field);
        }
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        jobs::declared()
    }

    fn tasks(&self) -> Vec<IntervalTask<ModuleContext>> {
        vec![same::nightly::task()]
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![
            EventDecl::of::<ContactCreated>(),
            EventDecl::of::<ContactUpdated>(),
            EventDecl::of::<TagAdded>(),
            EventDecl::of::<ContactMerged>(),
            EventDecl::of::<ContactParted>(),
        ]
    }

    fn audit_entries(&self) -> Vec<AuditDecl> {
        access::audit_entries()
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::PeoplePlan))
    }
}
