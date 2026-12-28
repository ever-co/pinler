// SPDX-License-Identifier: Apache-2.0
//! Who somebody is: accounts and the ways to sign in, sessions, visitors who start without an account, and the demo.
//!
//! Other modules ask about people through the contract `identity-api` and never read these tables.

mod accounts;
mod answers;
mod attempts;
mod checks;
mod connections;
mod cookies;
mod data;
mod demo;
mod formats;
mod hand_over;
mod hashing;
mod limits;
mod links;
mod mail_links;
mod mails;
mod methods;
mod migrations;
mod old_rows;
mod operations;
mod outside;
mod passwords;
mod people;
mod refusals;
mod sealing;
mod services;
mod sessions;
mod settings;
mod start;
mod surface;
mod sweep;
mod tables;
mod views;

use std::sync::Arc;

use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_http::ModuleRouter;
use ever_pinler_identity_api::{Accounts, People, Sessions, SignIn, Visitors};
use ever_pinler_identity_provider_api::IdentityProvider;
use ever_pinler_jobs::IntervalTask;
use ever_pinler_mail_api::Mail;
use ever_pinler_module_api::{DataPlan, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;

pub use crate::old_rows::{OldPassword, copy_old_password};

const ID: ModuleId = ModuleId::from_static("identity");

/// The module.
#[derive(Debug, Clone, Copy, Default)]
pub struct IdentityModule;

impl Module for IdentityModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Accounts and the ways to sign in, visitors without an account, and the roles of a demo.";
        let manifest = Manifest::module(ID, "Accounts", summary, Version::new(0, 1, 0))
            .always_on()
            .provides::<dyn Sessions>()
            .provides::<dyn People>()
            .provides::<dyn Accounts>()
            .provides::<dyn SignIn>()
            .provides::<dyn Visitors>()
            .uses::<dyn Mail>()
            .uses::<dyn IdentityProvider>();
        let variables = settings::variables().into_iter();
        variables.fold(manifest, Manifest::env)
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::DemoState))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        operations::router()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        services::register(registrar);
    }

    fn tasks(&self) -> Vec<IntervalTask<ModuleContext>> {
        vec![sweep::task(), demo::task()]
    }
}
