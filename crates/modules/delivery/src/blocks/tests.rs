// SPDX-License-Identifier: Apache-2.0
//! The list on a database, held to the suite of its contract, and what the suite cannot see: that a "no" outlives an
//! erase, a move and a new key, and that no two of them get lost in one another.

use std::collections::HashMap;
use std::sync::Arc;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Failure;
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{ContactId, IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::record::RecordRef;
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_db::{Db, TenantTxn};
use ever_pinler_delivery_api::testing::conformance::{self, Bench};
use ever_pinler_delivery_api::{
    AddEntry, AddedEntry, Addressee, AskBlocks, BlockReason, DeliverySuppression, EntryFor,
    EntryReason, Level, SignedUpAgain, Standing,
};
use ever_pinler_identity_api::People as Members;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, Module as _};
use ever_pinler_people_api::testing::{FakePeople, made_up_people, with_address};
use ever_pinler_people_api::{
    Contacts, Elsewhere, MAX_PEOPLE, MergeContacts, Whom, WrittenAddress,
};
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::{FakeTransaction, TEST_NOW, Transactions, call_in, two_workspaces};
use ever_pinler_vault::MasterKeyVault;
use sea_orm::ActiveValue::Set;
use time::{Duration, OffsetDateTime};

use super::*;
use crate::DeliveryModule;
use crate::data::DeliveryPlan;
use crate::tables::kinds::{By, Hours};
use crate::tables::{block_mark, settings};

mod clients;
pub(crate) mod kept;

/// The first key of a vault, and the one after it.
const FIRST: &str = "7a";
const SECOND: &str = "8b";

/// The variables of an installation with its first key.
pub(crate) const ONE_KEY: [(&str, &str); 1] = [("PINLER_CREDENTIALS_SECRET", FIRST)];

pub(crate) fn vault(variables: &[(&str, &str)]) -> Arc<MasterKeyVault> {
    let variables = variables.iter();
    let variables = variables.map(|(name, value)| ((*name).to_owned(), value.repeat(32)));
    let env: Env<HashMap<String, String>> = Env::from_source(variables.collect());
    let sealing = env.declared(&MasterKeyVault::variables());
    Arc::new(MasterKeyVault::read(&sealing.expect("its variables")).expect("a key"))
}

pub(crate) struct ModuleBench {
    database: TestDatabase,
    pub(crate) host: TestHost,
    db: Db,
    pub(crate) neighbours: Neighbours,
}

/// The modules beside this one.
#[derive(Default)]
pub(crate) struct Neighbours {
    pub(crate) people: FakePeople,
    projects: FakeProjects,
    pub(crate) identity: Arc<FakeIdentity>,
}

impl ModuleBench {
    async fn new() -> Self {
        let database = TestDatabase::migrated(DeliveryModule.migrations()).await;
        Self::over(database, Neighbours::default(), &ONE_KEY).await
    }

    async fn over(
        database: TestDatabase,
        neighbours: Neighbours,
        variables: &[(&str, &str)],
    ) -> Self {
        let host = TestHost::new(database.app_as(Role::Runtime).await)
            .vault(vault(variables))
            .offer::<dyn Contacts>(Arc::new(neighbours.people.clone()))
            .offer::<dyn Projects>(Arc::new(neighbours.projects.clone()))
            .offer::<dyn Members>(Arc::clone(&neighbours.identity) as _);
        Self {
            db: host.context(&DeliveryModule).db().clone(),
            database,
            host,
            neighbours,
        }
    }

    /// A project of a workspace with its site.
    pub(crate) fn site(&self, workspace: &Workspace, domain: &str) -> ProjectId {
        let id = ProjectId(SystemIds.next());
        self.neighbours.projects.add(Project {
            id,
            workspace_id: workspace.id,
            name: domain.to_owned(),
            domain: domain.to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        });
        id
    }

    /// One id of somebody a project knows.
    async fn person(&self, workspace: &Workspace, project: ProjectId, whom: Whom) -> ContactId {
        let mut wanted = with_address(project, "");
        wanted.whom = whom;
        let transaction = FakeTransaction::begin();
        let call = call_in(workspace);
        let found = self
            .neighbours
            .people
            .find_or_create(&call, &transaction, wanted)
            .await;
        transaction.keep();
        found.expect("an answer").expect("a person").contact.id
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
impl Bench for ModuleBench {
    fn suppression(&self) -> Arc<dyn DeliverySuppression> {
        self.host.service(&DeliveryModule)
    }

    async fn add_project(&self, workspace: &Workspace) -> ProjectId {
        self.site(workspace, "boats.test")
    }

    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        addresses: &[&str],
    ) -> Vec<ContactId> {
        if addresses.is_empty() {
            let login = SystemIds.next().to_string();
            let whom = Whom::Elsewhere(Elsewhere {
                host: "example.com".to_owned(),
                login,
                link: "https://example.com/somebody".to_owned(),
            });
            return vec![self.person(workspace, project, whom).await];
        }
        let mut ids = Vec::new();
        for address in addresses {
            let whom = Whom::Address((*address).into());
            ids.push(self.person(workspace, project, whom).await);
        }
        for before in &ids[1..] {
            let merge = MergeContacts {
                project,
                stays: ids[0],
                goes: *before,
                actor: Actor::LocalOwner,
            };
            let transaction = FakeTransaction::begin();
            let call = call_in(workspace);
            let merged = self
                .neighbours
                .people
                .merge(&call, &transaction, merge)
                .await;
            merged.expect("an answer").expect("one person");
            transaction.keep();
        }
        ids
    }

    async fn add_example(&self, workspace: &Workspace, project: ProjectId, _: &str) -> ContactId {
        let people = self.neighbours.people.fill(workspace.id, project);
        let example = made_up_people().iter().position(|person| person.example);
        people[example.expect("an example")]
    }

    async fn separate_clients(&self, workspace: &Workspace, on: bool) {
        let cx = self.host.context(&DeliveryModule);
        let txn = self.begin(workspace.id).await;
        let list = DoNotWrite { cx: &cx, txn: &txn };
        let said = list.say_separate(on, Actor::LocalOwner).await;
        said.expect("said");
        self.keep(txn).await;
    }

    async fn leave_out_shared(&self, workspace: &Workspace, project: ProjectId) {
        let txn = self.begin(workspace.id).await;
        let chosen = settings::ActiveModel {
            workspace_id: Set(workspace.id.uuid()),
            project_id: Set(project.uuid()),
            leave_out_shared: Set(true),
            hours: Set(Hours::default()),
            changed_by: Set(By(Actor::LocalOwner)),
            changed_at: Set(TEST_NOW),
        };
        let chosen = settings::Entity::insert(chosen).exec_without_returning(txn.conn());
        chosen.await.expect("chosen");
        self.keep(txn).await;
    }
}

macro_rules! suite {
    ($($name:ident => $case:ident,)*) => {
        $(#[tokio::test]
        async fn $name() {
            conformance::$case(&ModuleBench::new().await).await;
        })*
    };
}

suite! {
    a_no_holds_as_far_as_its_reason_goes => noting,
    everybody_is_answered_in_their_order => asking,
    a_no_holds_for_every_address_of_a_person => one_person,
    a_company_is_everybody_at_its_domain => companies,
    no_project_reads_what_another_one_noted => seen_from_another_project,
    a_separate_client_keeps_its_own_no => separate_clients,
    a_workspace_says_for_itself_whether_its_projects_are_separate => one_client_or_several,
    an_owner_takes_back_what_an_owner_may => lifting,
    a_corrected_answer_takes_back_what_it_did => sorted_wrongly,
    whoever_signs_up_again_takes_back_their_own_no => signing_up_again,
    a_list_from_elsewhere_is_taken_over_once => importing,
    examples_and_shared_addresses_are_left_out => beside_the_list,
    a_transaction_that_is_undone_leaves_nothing => undoing,
}
