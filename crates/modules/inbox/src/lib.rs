// SPDX-License-Identifier: Apache-2.0
//! The conversations of a project with people. An answer to a mail finds the conversation it belongs to, whoever wrote it
//! gets the right to an answer until they say "never again", and what waits in another part shows here too.
//!
//! A mailbox holds private mail. Of a mail that answers nothing of ours, nothing is kept, shown or logged, and no log of
//! this module ever holds a subject or a text.

mod addresses;
mod data;
mod domain;
mod elsewhere;
mod figures;
mod halt;
mod keys;
mod migrations;
mod persons;
mod reply;
mod service;
mod store;
mod tables;
mod ways;

use std::sync::Arc;

use ever_pinler_core::name::ModuleId;
use ever_pinler_db::MigrationSet;
use ever_pinler_delivery_api::{DeliverySend, DeliverySenders};
use ever_pinler_events::EventDecl;
use ever_pinler_inbox_api::{AnswerReceived, InboxElsewhere, InboxThreads};
use ever_pinler_module_api::{DataPlan, Module, ServiceRegistrar};
use ever_pinler_people_api::Contacts;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;

use crate::elsewhere::ElsewhereService;
use crate::service::ThreadsService;

const ID: ModuleId = ModuleId::from_static("inbox");

/// The module, as the composition adds it.
#[derive(Debug, Clone, Copy, Default)]
pub struct InboxModule;

impl Module for InboxModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "What people answered, whose turn it is, and the right to write back.";
        Manifest::module(ID, "Inbox", summary, Version::new(0, 1, 0))
            .provides::<dyn InboxThreads>()
            .provides::<dyn InboxElsewhere>()
            .requires::<dyn Contacts>()
            .uses::<dyn DeliverySend>()
            .uses::<dyn DeliverySenders>()
    }

    fn migrations(&self) -> Option<MigrationSet> {
        let set = MigrationSet::of_module(&ID, migrations::all, tables::declared());
        Some(set)
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.provide::<dyn InboxThreads>(|cx| Arc::new(ThreadsService(cx.clone())));
        registrar.provide::<dyn InboxElsewhere>(|cx| Arc::new(ElsewhereService(cx.clone())));
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![EventDecl::of::<AnswerReceived>()]
    }

    fn data_plan(&self) -> Option<Arc<dyn DataPlan>> {
        Some(Arc::new(data::InboxPlan))
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_module_api::module_problems;

    use super::*;

    #[test]
    fn the_module_fits_together() {
        let found = module_problems(&InboxModule, &Version::new(0, 1, 0));
        assert_eq!(found, Vec::<String>::new());
    }
}
