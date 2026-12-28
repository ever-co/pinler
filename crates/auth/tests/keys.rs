// SPDX-License-Identifier: Apache-2.0
//! Keys: the operator's and the demo's from memory, integration keys from their store, and which one decides.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ever_pinler_auth::native::{KeyBook, Keys, MissingWorkspace};
use ever_pinler_auth::settings::{AuthSettings, DEMO_ROLES, Installation};
use ever_pinler_core::access::APPROVE;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Caller, Principal, Workspace, WorkspaceKind};
use ever_pinler_core::secret::Secret;
use ever_pinler_identity_api::testing::{FakeIdentity, person, person_bound_to};
use ever_pinler_identity_api::{People, PersonCard, PersonKind};
use ever_pinler_test_utils::{TEST_NOW, call_in};
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use ever_pinler_workspaces_api::{IntegrationKey, IntegrationKeys, KeyDigest, KeyScope};
use sha2::{Digest as _, Sha256};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

const OPERATOR_KEY: &str = "acme-operator-key-made-up-for-tests-000";
const DEMO_SECRET: &str = "made-up-demo-secret-of-the-golden-files-0";
const KEY_ID: KeyId = KeyId(Uuid::from_u128(0x7E));

/// The store of integration keys, counting its reads, and failing when asked to.
struct Store {
    keys: FakeWorkspaces,
    reads: AtomicUsize,
    failing: bool,
}

impl Store {
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl IntegrationKeys for Store {
    async fn find(&self, call: &Call, digest: KeyDigest) -> Answer<Option<IntegrationKey>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.failing {
            return Err(CallError::retry(
                "unavailable",
                "the store of the test does not answer",
            ));
        }
        self.keys.find(call, digest).await
    }

    async fn approves_for(&self, call: &Call, id: KeyId) -> Answer<Option<PersonId>> {
        self.keys.approves_for(call, id).await
    }
}

struct World {
    identity: FakeIdentity,
    store: Arc<Store>,
    settings: AuthSettings,
    keys: Keys,
    acme: Workspace,
}

fn workspace(id: u128, name: &str, kind: WorkspaceKind) -> Workspace {
    Workspace {
        id: WorkspaceId(Uuid::from_u128(id)),
        name: WorkspaceName::parse(name).expect("a name"),
        kind,
    }
}

fn made_at_start() -> Vec<Workspace> {
    let acme = workspace(1, "acme", WorkspaceKind::Operator);
    let roles = DEMO_ROLES.iter().zip([10, 11, 12]);
    let demo = roles.map(|(role, id)| workspace(id, role.workspace.as_str(), WorkspaceKind::Demo));
    std::iter::once(acme).chain(demo).collect()
}

fn settings(operator_keys: &str) -> AuthSettings {
    let pairs = [
        ("PINLER_API_KEYS", operator_keys),
        ("PINLER_DEMO", "true"),
        ("PINLER_DEMO_SECRET", DEMO_SECRET),
    ];
    let source: HashMap<String, String> = pairs
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    AuthSettings::read(&source, Installation::Hosted).expect("it starts")
}

fn world_with(operator_keys: &str, failing: bool) -> World {
    let identity = FakeIdentity::new();
    let people: Arc<dyn People> = Arc::new(identity.clone());
    let store = Arc::new(Store {
        keys: FakeWorkspaces::new(Arc::clone(&people)),
        reads: AtomicUsize::new(0),
        failing,
    });
    let settings = settings(operator_keys);
    let workspaces = made_at_start();
    let book = KeyBook::of(&settings, &workspaces).expect("every workspace was made");
    let keys = Keys::new(book, store.clone(), people);
    let acme = workspaces[0].clone();
    World {
        identity,
        store,
        settings,
        keys,
        acme,
    }
}

fn world() -> World {
    world_with(&format!(r#"{{"acme":"{OPERATOR_KEY}"}}"#), false)
}

fn integration_value(sign: char) -> String {
    format!("pnl_{}", sign.to_string().repeat(43))
}

fn digest_of(value: &str) -> KeyDigest {
    KeyDigest(Sha256::digest(value).into())
}

fn key_of(owner: &PersonCard, scope: KeyScope) -> IntegrationKey {
    IntegrationKey {
        id: KEY_ID,
        person: owner.id,
        workspace: owner.own_workspace.id,
        scope,
        ends_at: TEST_NOW + Duration::DAY,
        revoked_at: None,
        may_approve: None,
    }
}

async fn check_at(world: &World, value: &str, now: OffsetDateTime) -> Answer<Option<Principal>> {
    let call = call_in(&world.acme);
    world.keys.check(&call, &Secret::new(value), now).await
}

async fn check(world: &World, value: &str) -> Option<Principal> {
    check_at(world, value, TEST_NOW)
        .await
        .expect("the stores answer")
}

#[tokio::test]
async fn keys_of_the_operator_and_the_demo_let_in_their_caller_without_a_read() {
    let world = world();
    let operator = check(&world, OPERATOR_KEY).await;
    let expected = Principal {
        workspace: world.acme.clone(),
        caller: Caller::OperatorKey,
    };
    assert_eq!(operator, Some(expected));

    let demo = world.settings.demo.as_ref().expect("the demo is on");
    let (_, founder_key) = demo
        .role_keys()
        .find(|(role, _)| role.id == "founder")
        .expect("a founder");
    let founder = check(&world, founder_key.reveal())
        .await
        .expect("the founder");
    assert_eq!(founder.workspace.name.as_str(), "demo-founder");
    let founder_caller = Caller::DemoRole {
        id: "founder".to_owned(),
    };
    assert_eq!(founder.caller, founder_caller);

    assert_eq!(
        check(&world, "made-up-key-that-nobody-set-in-the-tests").await,
        None
    );
    assert_eq!(world.store.reads(), 0);
}

#[tokio::test]
async fn only_a_value_with_the_form_of_an_integration_key_is_looked_up() {
    let world = world();
    assert_eq!(check(&world, &integration_value('j')).await, None);
    assert_eq!(world.store.reads(), 1);
    assert_eq!(
        check(&world, &format!("pnl_{}", "j".repeat(42))).await,
        None
    );
    assert_eq!(world.store.reads(), 1);
}

#[tokio::test]
async fn an_integration_key_works_in_the_workspace_of_its_owner_with_its_scope() {
    let world = world();
    let owner = person(1);
    world.identity.add_person(owner.clone());
    let value = integration_value('k');
    world
        .store
        .keys
        .add_key(digest_of(&value), key_of(&owner, KeyScope::Research));
    let found = check(&world, &value).await.expect("a caller");
    assert_eq!(found.workspace, owner.own_workspace);
    let caller = Caller::IntegrationKey {
        id: KEY_ID,
        scopes: BTreeSet::from([KeyScope::Research.name()]),
    };
    assert_eq!(found.caller, caller);
}

#[tokio::test]
async fn a_key_an_owner_allowed_also_holds_the_scope_to_approve() {
    let world = world();
    let owner = person(1);
    world.identity.add_person(owner.clone());
    let value = integration_value('k');
    let key = IntegrationKey {
        may_approve: Some(owner.id),
        ..key_of(&owner, KeyScope::Read)
    };
    world.store.keys.add_key(digest_of(&value), key);
    let found = check(&world, &value).await.expect("a caller");
    let scopes = BTreeSet::from([KeyScope::Read.name(), APPROVE]);
    assert_eq!(found.scopes(), Some(&scopes));
}

#[tokio::test]
async fn a_stored_key_decides_alone_over_the_same_value_of_the_operator() {
    let value = integration_value('k');
    let world = world_with(&format!(r#"{{"acme":"{value}"}}"#), false);
    let owner = person(1);
    world.identity.add_person(owner.clone());
    let revoked = IntegrationKey {
        revoked_at: Some(TEST_NOW - Duration::HOUR),
        ..key_of(&owner, KeyScope::Read)
    };
    world.store.keys.add_key(digest_of(&value), revoked);
    assert_eq!(check(&world, &value).await, None);

    world
        .store
        .keys
        .add_key(digest_of(&value), key_of(&owner, KeyScope::Read));
    let found = check(&world, &value).await.expect("a caller");
    assert_eq!(found.workspace, owner.own_workspace);
    assert_ne!(found.caller, Caller::OperatorKey);
}

#[tokio::test]
async fn a_stored_key_ends_at_its_end() {
    let world = world();
    let owner = person(1);
    world.identity.add_person(owner.clone());
    let value = integration_value('k');
    let key = key_of(&owner, KeyScope::Read);
    world.store.keys.add_key(digest_of(&value), key);
    let at = |seconds: i64| key.ends_at + Duration::seconds(seconds);
    let works = |found: Answer<Option<Principal>>| found.expect("the stores answer").is_some();
    assert!(works(check_at(&world, &value, at(-1)).await));
    assert!(!works(check_at(&world, &value, at(0)).await));
    assert!(!works(check_at(&world, &value, at(1)).await));
}

#[tokio::test]
async fn an_owner_without_a_proven_address_or_with_another_workspace_stops_the_key() {
    let world = world();
    let unproven = PersonCard {
        kind: PersonKind::Account {
            email_proven: false,
        },
        ..person(2)
    };
    world.identity.add_person(unproven.clone());
    let value = integration_value('u');
    world
        .store
        .keys
        .add_key(digest_of(&value), key_of(&unproven, KeyScope::Read));
    assert_eq!(check(&world, &value).await, None);

    let owner = person(3);
    world.identity.add_person(owner.clone());
    let value = integration_value('b');
    world
        .store
        .keys
        .add_key(digest_of(&value), key_of(&owner, KeyScope::Read));
    assert!(check(&world, &value).await.is_some());
    world.identity.add_person(person_bound_to(3, &world.acme));
    assert_eq!(check(&world, &value).await, None);
}

#[tokio::test]
async fn a_store_that_does_not_answer_is_an_error_and_never_nobody() {
    let world = world_with(&format!(r#"{{"acme":"{OPERATOR_KEY}"}}"#), true);
    let failed = check_at(&world, &integration_value('k'), TEST_NOW).await;
    assert!(failed.is_err());
    let operator = check_at(&world, OPERATOR_KEY, TEST_NOW).await;
    assert!(operator.expect("no read for this one").is_some());
}

#[test]
fn a_key_whose_workspace_was_not_made_at_start_is_named() {
    let settings = settings(&format!(r#"{{"acme":"{OPERATOR_KEY}"}}"#));
    let missing = KeyBook::of(&settings, &[]).expect_err("acme is missing");
    assert_eq!(
        missing,
        MissingWorkspace(WorkspaceName::from_static("acme"))
    );
}

#[test]
fn printing_the_keys_shows_no_key() {
    let world = world();
    let printed = format!("{:?}", world.keys);
    assert!(printed.contains("4 keys"), "{printed}");
    assert!(!printed.contains(OPERATOR_KEY), "{printed}");
}
