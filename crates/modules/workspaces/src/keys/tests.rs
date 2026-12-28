// SPDX-License-Identifier: Apache-2.0
//! Making, listing and revoking keys, on a database as both roles.

use std::sync::Arc;

use ever_pinler_core::id::KeyId;
use ever_pinler_core::principal::{CallerKind, Workspace, WorkspaceKind};
use ever_pinler_db::testing::{ROLES, Role, TestDatabase};
use ever_pinler_db::workspaces;
use ever_pinler_events::Actor;
use ever_pinler_identity_api::testing::{FakeIdentity, person, person_bound_to};
use ever_pinler_identity_api::{People, PersonCard};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use ever_pinler_vault::fingerprint;
use ever_pinler_workspaces_api::{IntegrationKeys as _, KeyDigest, KeyScope};
use time::Duration;

use super::NewKey;
use crate::WorkspacesModule;
use crate::service::WorkspacesService;

struct Bench {
    _database: TestDatabase,
    host: TestHost,
    service: WorkspacesService,
}

impl Bench {
    async fn new(role: Role) -> Self {
        let database = TestDatabase::migrated(WorkspacesModule.migrations()).await;
        let db = database.app_as(role).await;
        let identity = FakeIdentity::new();
        let people: Arc<dyn People> = Arc::new(identity);
        let host = TestHost::new(db).offer::<dyn People>(people);
        let service = WorkspacesService(host.context(&WorkspacesModule));
        Self {
            _database: database,
            host,
            service,
        }
    }

    async fn add_workspace(&self, workspace: &Workspace) {
        let txn = self
            .service
            .0
            .db()
            .plain_txn()
            .await
            .expect("a transaction");
        workspaces::add(&txn, workspace, TEST_NOW)
            .await
            .expect("an answer");
        txn.commit().await.expect("what was done is kept");
    }

    async fn issue(
        &self,
        card: &PersonCard,
        name: &str,
        days: u16,
    ) -> (crate::tables::key::Model, String) {
        let wanted = NewKey {
            name: name.to_owned(),
            scope: KeyScope::Read,
            days,
        };
        let (made, text) = self.service.issue_key(card, wanted).await.expect("a key");
        (made, text.reveal().to_owned())
    }
}

#[tokio::test]
async fn a_key_is_shown_once_and_found_by_its_digest() {
    for role in ROLES {
        let bench = Bench::new(role).await;
        let ada = person(1);
        bench.add_workspace(&ada.own_workspace).await;
        let (made, text) = bench.issue(&ada, "Works", 90).await;
        let random = text.strip_prefix("pnl_").expect("the mark of a key");
        let fits = |one: u8| one.is_ascii_alphanumeric() || b"-_".contains(&one);
        assert!(random.len() == 43 && random.bytes().all(fits), "{text}");
        assert_eq!(
            (made.created_at, made.ends_at),
            (TEST_NOW, TEST_NOW + Duration::days(90))
        );
        assert_eq!(made.workspace_id, ada.own_workspace.id.uuid());

        let call = bench.service.0.call(&ada.own_workspace);
        let digest = KeyDigest(fingerprint(&text));
        let found = bench.service.find(&call, digest).await.expect("an answer");
        let found = found.expect("the key");
        assert_eq!(
            (found.id, found.person, found.scope),
            (KeyId(made.id), ada.id, KeyScope::Read)
        );
        assert_eq!(found.workspace, ada.own_workspace.id);
        let (_, second) = bench.issue(&ada, "Works", 1).await;
        assert_ne!(second, text, "every key is new");
    }
}

#[tokio::test]
async fn keys_are_listed_newest_first_also_those_of_a_workspace_that_was_theirs() {
    for role in ROLES {
        let bench = Bench::new(role).await;
        let ada = person(1);
        let ben = person(2);
        let [acme, _] = two_workspaces();
        let acme = Workspace {
            kind: WorkspaceKind::Operator,
            ..acme
        };
        bench.add_workspace(&ada.own_workspace).await;
        bench.add_workspace(&acme).await;
        let (before, _) = bench.issue(&ada, "Before", 90).await;
        bench.host.clock().advance(Duration::MINUTE);
        let (after, _) = bench.issue(&person_bound_to(1, &acme), "After", 90).await;
        assert_eq!(
            after.workspace_id,
            acme.id.uuid(),
            "a key works where its person works"
        );

        let listed = bench.service.keys_of(ada.id).await.expect("the keys");
        let names: Vec<&str> = listed.iter().map(|key| key.name.as_str()).collect();
        assert_eq!(names, ["After", "Before"]);
        assert_eq!(listed[1], before);
        let theirs = bench.service.keys_of(ben.id).await.expect("the keys");
        assert!(theirs.is_empty(), "{theirs:?}");
    }
}

#[tokio::test]
async fn a_second_revocation_keeps_the_first_time() {
    for role in ROLES {
        let bench = Bench::new(role).await;
        let ada = person(1);
        let ben = person(2);
        bench.add_workspace(&ada.own_workspace).await;
        let (made, _) = bench.issue(&ada, "Works", 90).await;
        let id = KeyId(made.id);

        let by_another = bench.service.revoke_key(ben.id, id).await;
        let refused = by_another.expect_err("a key of somebody else");
        assert_eq!(refused.problem.message, "Integration key not found.");
        let nobody = bench
            .service
            .revoke_key(ada.id, KeyId(CountedIds::nth(9)))
            .await;
        assert_eq!(nobody.expect_err("no such key").problem.status, 404);

        bench.service.revoke_key(ada.id, id).await.expect("revoked");
        let first = TEST_NOW;
        bench.host.clock().advance(Duration::HOUR);
        bench
            .service
            .revoke_key(ada.id, id)
            .await
            .expect("revoked again");
        let listed = bench.service.keys_of(ada.id).await.expect("the keys");
        assert_eq!(listed[0].revoked_at, Some(first));
    }
}

#[tokio::test]
async fn the_record_of_changes_holds_who_let_a_key_approve_and_who_took_it_back() {
    for role in ROLES {
        let bench = Bench::new(role).await;
        let ada = person(1);
        let ben = person(2);
        bench.add_workspace(&ada.own_workspace).await;
        let (made, _) = bench.issue(&ada, "Works", 90).await;
        let id = KeyId(made.id);
        let service = &bench.service;
        assert_eq!(made.approval_by, None, "a new key has no right");

        let by_another = service.let_approve(&ben, id, true).await;
        let refused = by_another.expect_err("a key of somebody else");
        assert_eq!(refused.problem.message, "Integration key not found.");
        for may_approve in [true, true, false, false] {
            let changed = service.let_approve(&ada, id, may_approve).await;
            let expected = may_approve.then_some(ada.id.uuid());
            assert_eq!(changed.expect("the key").approval_by, expected);
        }
        let written = bench.host.audit();
        let said: Vec<_> = written
            .iter()
            .map(|one| &one.details["mayApprove"])
            .collect();
        assert_eq!(said, [true, false], "one entry for each change");
        for entry in &written {
            assert_eq!(entry.entry_type.as_str(), "workspaces.key.approval");
            assert_eq!(entry.record, Some(made.id));
            let by_ada = Actor::Caller {
                kind: CallerKind::Account,
                person: Some(ada.id),
                key: None,
            };
            assert_eq!(entry.actor, by_ada);
        }
    }
}

#[tokio::test]
async fn a_key_that_opens_nothing_gets_no_right_and_may_lose_it() {
    for role in ROLES {
        let bench = Bench::new(role).await;
        let ada = person(1);
        let [acme, _] = two_workspaces();
        bench.add_workspace(&ada.own_workspace).await;
        let (made, _) = bench.issue(&ada, "Works", 1).await;
        let id = KeyId(made.id);
        let service = &bench.service;
        service.let_approve(&ada, id, true).await.expect("the key");
        let moved = person_bound_to(1, &acme);
        let refused = service.let_approve(&moved, id, true).await;
        let refused = refused.expect_err("its workspace is no longer theirs");
        assert_eq!(refused.problem.code, "key_ended");

        bench.host.clock().advance(Duration::DAY);
        let refused = service.let_approve(&ada, id, true).await;
        let refused = refused.expect_err("it has ended");
        assert_eq!(
            refused.problem.message,
            "This key has ended. Make a new one."
        );
        let taken_back = service.let_approve(&moved, id, false).await;
        assert_eq!(taken_back.expect("the key").approval_by, None);
    }
}
