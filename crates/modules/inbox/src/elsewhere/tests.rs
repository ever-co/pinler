// SPDX-License-Identifier: Apache-2.0
//! Two sample modules whose records show in the inbox, held to the suite of the contract, and one that finds no inbox.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::id::{ContactId, IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{ROLES, Role, TestDatabase};
use ever_pinler_db::{Db, TenantTxn};
use ever_pinler_http::ApiResult;
use ever_pinler_inbox_api::testing::elsewhere::{
    ElsewhereBench, keeping_apart, kinds, showing, undoing,
};
use ever_pinler_inbox_api::{ElsewhereAsked, ElsewhereTold, ShownElsewhere};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Answers, Module, ServiceRegistrar, Unavailable};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{Transactions, call_in, two_workspaces};

use super::*;
use crate::InboxModule;
use crate::store::record;
use crate::tables::tests::begin;

/// A module with one kind of record that shows in the inbox.
struct Sample(ElsewhereDecl);

impl Sample {
    fn all() -> [Self; 2] {
        let [letters, entries] = kinds().try_into().expect("two kinds");
        [Self(letters), Self(entries)]
    }
}

impl Module for Sample {
    fn id(&self) -> ModuleId {
        let (module, _) = self.0.name.as_str().split_once('.').expect("two words");
        ModuleId::parse(module).expect("the name of a module")
    }

    fn manifest(&self) -> Manifest {
        let summary = "Its records show in the inbox.";
        Manifest::module(self.id(), "Sample", summary, Version::new(0, 1, 0))
            .declares::<ElsewhereDecl>()
            .uses::<dyn InboxElsewhere>()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.declares(self.0.clone(), HasNone);
    }
}

/// Answers for a part that has no record now.
struct HasNone;

#[async_trait]
impl Answers<ElsewhereDecl> for HasNone {
    async fn answer(
        &self,
        _: &ModuleContext,
        _: &TenantScope,
        asked: &ElsewhereAsked,
    ) -> ApiResult<ElsewhereTold> {
        Ok(match asked {
            ElsewhereAsked::Open { .. } => ElsewhereTold::Open(Vec::new()),
            ElsewhereAsked::Lines { .. } => ElsewhereTold::Lines(Vec::new()),
        })
    }
}

struct ModuleBench {
    _database: TestDatabase,
    host: TestHost,
    db: Db,
}

impl ModuleBench {
    async fn new(role: Role) -> Self {
        let database = TestDatabase::migrated(InboxModule.migrations()).await;
        let db = database.app_as(role).await;
        let [letters, entries] = Sample::all();
        let host = TestHost::new(db.clone()).beside(letters).beside(entries);
        Self {
            _database: database,
            host,
            db,
        }
    }
}

#[async_trait]
impl Transactions for ModuleBench {
    type Transaction = TenantTxn;

    async fn begin(&self, workspace: WorkspaceId) -> TenantTxn {
        self.db.begin(workspace).await
    }

    async fn keep(&self, transaction: TenantTxn) {
        self.db.keep(transaction).await;
    }

    async fn undo(&self, transaction: TenantTxn) {
        self.db.undo(transaction).await;
    }
}

#[async_trait]
impl ElsewhereBench for ModuleBench {
    fn elsewhere(&self) -> Arc<dyn InboxElsewhere> {
        self.host.service::<dyn InboxElsewhere>(&InboxModule)
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(SystemIds.next())
    }

    async fn add_person(&self, _: &Workspace, _: ProjectId) -> ContactId {
        ContactId(SystemIds.next())
    }

    async fn shown(
        &self,
        of: &Workspace,
        project: ProjectId,
    ) -> BTreeMap<RecordRef, ShownElsewhere> {
        let txn = begin(&self.db, of.id).await;
        let rows = elsewhere::Entity::find()
            .filter(C::WorkspaceId.eq(of.id.uuid()))
            .filter(C::ProjectId.eq(project.uuid()))
            .all(txn.conn())
            .await;
        let rows = rows.expect("an answer").into_iter().map(|row| {
            let shown = ShownElsewhere {
                contact: row.contact_id.map(ContactId),
                waits: row.waits,
                at: row.changed_at,
            };
            let named = record(&row.module, &row.kind, row.record_id);
            (named.expect("a record"), shown)
        });
        rows.collect()
    }
}

#[tokio::test]
async fn a_record_of_another_part_shows_until_the_part_says_no() {
    for role in ROLES {
        showing(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn it_goes_with_the_transaction_of_its_part() {
    for role in ROLES {
        undoing(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn a_project_sees_its_own_records() {
    for role in ROLES {
        keeping_apart(&ModuleBench::new(role).await).await;
    }
}

/// A part whose workspace has no inbox changes its record all the same.
#[tokio::test]
async fn without_an_inbox_a_part_goes_on() {
    let database = TestDatabase::migrated(InboxModule.migrations()).await;
    let [letters, _] = Sample::all();
    let db = database.app_as(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let scope = call_in(&acme).scope().expect("a workspace");
    let alone = TestHost::new(db.clone()).context(&letters);
    let nobody = alone.service::<dyn InboxElsewhere>(&scope).await;
    assert!(matches!(nobody, Err(Unavailable::NotInstalled)));
    let host = TestHost::new(db).switched_off::<dyn InboxElsewhere>();
    let nobody = host.context(&letters);
    let nobody = nobody.service::<dyn InboxElsewhere>(&scope).await;
    assert!(matches!(nobody, Err(Unavailable::SwitchedOff)));
}
