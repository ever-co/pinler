// SPDX-License-Identifier: Apache-2.0
//! The service on a database, held to the suite every implementation of `workspaces-api` passes, as both roles.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{self, ROLES, TestDatabase, remove_workspace};
use ever_pinler_db::{Connections, Db, PoolSettings, unanswered, workspaces};
use ever_pinler_identity_api::testing::{FakeIdentity, person};
use ever_pinler_identity_api::{People, PersonCard, WorkspaceOwner};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use ever_pinler_workspaces_api::testing::conformance::{self, Bench};
use ever_pinler_workspaces_api::{
    IntegrationKey, IntegrationKeys, KeyDigest, Membership, Memberships,
};
use sea_orm::{ActiveModelTrait as _, EntityTrait as _, IntoActiveModel as _};
use time::{Duration, OffsetDateTime};

use crate::WorkspacesModule;
use crate::store;
use crate::tables::{key, member};

struct ModuleBench {
    _database: TestDatabase,
    db: Db,
    identity: FakeIdentity,
    memberships: Arc<dyn Memberships>,
    keys: Arc<dyn IntegrationKeys>,
}

impl ModuleBench {
    async fn new(role: testing::Role) -> Self {
        let database = TestDatabase::migrated(WorkspacesModule.migrations()).await;
        without_workspaces(&database).await;
        let db = database.app_as(role).await;
        let identity = FakeIdentity::new();
        let host = TestHost::new(db.clone()).offer::<dyn People>(Arc::new(identity.clone()));
        Self {
            _database: database,
            memberships: host.service::<dyn Memberships>(&WorkspacesModule),
            keys: host.service::<dyn IntegrationKeys>(&WorkspacesModule),
            db,
            identity,
        }
    }
}

/// The suite adds the workspaces it needs, with the kind it needs, so the two of the test database go.
async fn without_workspaces(database: &TestDatabase) {
    let txn = database.owner().await.txn().await.expect("a transaction");
    for workspace in two_workspaces() {
        remove_workspace(&txn, workspace.id)
            .await
            .expect("it is gone");
    }
    txn.commit().await.expect("what was done is kept");
}

fn row_of(key: &IntegrationKey) -> key::Model {
    key::Model {
        id: key.id.uuid(),
        workspace_id: key.workspace.uuid(),
        person_id: key.person.uuid(),
        name: "Made up".to_owned(),
        scope: key.scope.into(),
        created_at: TEST_NOW - Duration::DAY,
        ends_at: key.ends_at,
        revoked_at: key.revoked_at,
        approval_by: key.may_approve.map(PersonId::uuid),
    }
}

#[async_trait]
impl Bench for ModuleBench {
    fn memberships(&self) -> Arc<dyn Memberships> {
        self.memberships.clone()
    }

    fn integration_keys(&self) -> Arc<dyn IntegrationKeys> {
        self.keys.clone()
    }

    fn identity(&self) -> &FakeIdentity {
        &self.identity
    }

    async fn add_workspace(&self, workspace: &Workspace) {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let added = workspaces::add(&txn, workspace, TEST_NOW).await;
        added.expect("an answer");
        txn.commit().await.expect("what was done is kept");
    }

    async fn add_member(
        &self,
        person: PersonId,
        workspace: &Workspace,
        role: Role,
        at: OffsetDateTime,
    ) {
        let joined = member::Model {
            workspace_id: workspace.id.uuid(),
            person_id: person.uuid(),
            role: role.into(),
            invited_by: None,
            created_at: at,
        };
        let txn = self.db.plain_txn().await.expect("a transaction");
        let added = store::members::add(&txn, joined).await;
        assert!(added.expect("an answer"), "a new member");
        txn.commit().await.expect("what was done is kept");
    }

    async fn add_key(&self, digest: KeyDigest, key: &IntegrationKey) {
        let scope = TenantScope::for_workspace(key.workspace);
        let txn = self.db.tenant_txn(&scope).await.expect("a transaction");
        let row = row_of(key);
        let found = key::Entity::find_by_id(row.id).one(txn.conn()).await;
        if found.expect("an answer").is_some() {
            let changed = row.into_active_model().reset_all().update(txn.conn()).await;
            changed.expect("the key is changed");
        } else {
            store::keys::add(&txn, row, digest)
                .await
                .expect("the key is stored");
        }
        txn.commit().await.expect("what was done is kept");
    }
}

#[tokio::test]
async fn members_have_their_roles_and_workspaces() {
    for role in ROLES {
        conformance::memberships(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn a_workspace_lists_its_people() {
    for role in ROLES {
        conformance::people_of_a_workspace(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn keys_are_found_by_their_digest() {
    for role in ROLES {
        conformance::integration_keys(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn a_key_approves_for_the_owner_who_let_it() {
    for role in ROLES {
        conformance::keys_that_approve(&ModuleBench::new(role).await).await;
    }
}

/// The sign-in module as it will be: it takes a connection of the same pool for each answer.
struct PeopleOnTheSamePool {
    db: Db,
    identity: FakeIdentity,
}

#[async_trait]
impl People for PeopleOnTheSamePool {
    async fn find(&self, call: &Call, ids: Vec<PersonId>) -> Answer<Vec<PersonCard>> {
        let txn = self.db.plain_txn().await.map_err(unanswered)?;
        let found = self.identity.find(call, ids).await;
        txn.commit().await.map_err(unanswered)?;
        found
    }

    async fn owners_of(
        &self,
        call: &Call,
        workspaces: Vec<WorkspaceId>,
    ) -> Answer<Vec<WorkspaceOwner>> {
        let txn = self.db.plain_txn().await.map_err(unanswered)?;
        let found = self.identity.owners_of(call, workspaces).await;
        txn.commit().await.map_err(unanswered)?;
        found
    }
}

/// Review 16 R2: the question of a role ends its transaction before it asks the sign-in module. With one connection, a
/// question that kept its transaction open waited for itself until the pool gave up, and so would five on five.
#[tokio::test]
async fn a_role_is_answered_on_a_pool_of_one_connection() {
    let database = TestDatabase::migrated(WorkspacesModule.migrations()).await;
    let mut settings = database.settings();
    settings.pool = PoolSettings {
        connections: 1,
        wait: std::time::Duration::from_secs(2),
        ..settings.pool
    };
    let connections = Connections::open(&settings).await;
    let db = connections.expect("the database of the test answers").app;
    let identity = FakeIdentity::new();
    let guest = person(2);
    identity.add_person(guest.clone());
    let people = PeopleOnTheSamePool {
        db: db.clone(),
        identity: identity.clone(),
    };
    let host = TestHost::new(db.clone()).offer::<dyn People>(Arc::new(people));
    let bench = ModuleBench {
        _database: database,
        memberships: host.service::<dyn Memberships>(&WorkspacesModule),
        keys: host.service::<dyn IntegrationKeys>(&WorkspacesModule),
        db,
        identity,
    };
    let [_, shared] = two_workspaces();
    bench
        .add_member(guest.id, &shared, Role::Editor, TEST_NOW)
        .await;
    let call = host.context(&WorkspacesModule).call(&shared);
    let asked = Membership {
        person: guest.id,
        workspace: shared.id,
    };
    let role = bench.memberships.role(&call, asked).await;
    assert_eq!(role.expect("an answer"), Some(Role::Editor));
}
