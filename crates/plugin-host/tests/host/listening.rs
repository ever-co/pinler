// SPDX-License-Identifier: Apache-2.0
//! Only a module that listens to the events that may leave can read those of other modules again.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::{ModuleId, TaskName};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_events::{Audience, EventEnvelope, EventHandler, ListenerDecl, Question};
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::{Module, ModuleContext};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_host::Registry;

use crate::support::{module, start};

/// A module with a listener for this audience.
struct Listens(&'static str, Audience);

struct Ear;

#[async_trait]
impl Question for Ear {
    async fn wants(&self, _: &Txn, _: WorkspaceId, _: &EventEnvelope) -> Result<bool, DbErr> {
        Ok(false)
    }
}

#[async_trait]
impl EventHandler<ModuleContext> for Ear {
    async fn handle(&self, _: &ModuleContext, _: &EventEnvelope) -> Result<(), JobError> {
        Ok(())
    }
}

impl Module for Listens {
    fn id(&self) -> ModuleId {
        ModuleId::from_static(self.0)
    }

    fn manifest(&self) -> Manifest {
        module(self.0).manifest
    }

    fn listeners(&self) -> Vec<ListenerDecl<ModuleContext>> {
        let name = TaskName::from_static("hear");
        vec![ListenerDecl::new(name, self.1, Ear, Ear)]
    }
}

#[tokio::test]
async fn only_who_listens_to_what_leaves_reads_it_again() {
    let database = TestDatabase::migrated([]).await;
    let db = database.app().await;
    let registry = Registry::default()
        .module(Listens("outside", Audience::Webhooks))
        .module(Listens("screens", Audience::WebApp))
        .module(module("notes"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    for (id, expected) in [
        ("outside", "this outbox keeps no event to read again"),
        (
            "screens",
            "screens does not listen to the events that leave",
        ),
        ("notes", "notes does not listen to the events that leave"),
    ] {
        let read = running.context(id).events().leaving(&txn, &[]).await;
        let expected = DbErr::Custom(expected.to_owned());
        assert_eq!(read, Err(expected), "{id}");
    }
}
