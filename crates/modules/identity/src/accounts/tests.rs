// SPDX-License-Identifier: Apache-2.0
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::Db;
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::TEST_NOW;
use futures_util::future::join_all;

use super::*;
use crate::IdentityModule;
use crate::sessions::{self, Client, Opening};

struct Bench {
    _database: TestDatabase,
    db: Db,
}

impl Bench {
    async fn new() -> Self {
        let database = TestDatabase::migrated(IdentityModule.migrations()).await;
        let db = database.app_as(Role::Runtime).await;
        Self {
            _database: database,
            db,
        }
    }

    /// A person whose address is not proven, with a password, a connection to another server and a session: what
    /// somebody who registered an address that is not theirs could have set up.
    async fn registered_by_another(&self) -> PersonId {
        let id = SystemIds.next();
        let person = PersonId(id);
        let txn = self.db.plain_txn().await.expect("a transaction");
        let row = person::ActiveModel {
            id: Set(id),
            kind: Set(Kind::Account),
            name: Set("Somebody Else".to_owned()),
            email: Set(Some(format!("{id}@example.test"))),
            email_proven: Set(false),
            picture: Set(None),
            personal_workspace_id: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        row.insert(txn.conn()).await.expect("a person");
        let password = password::ActiveModel {
            id: Set(SystemIds.next()),
            person_id: Set(id),
            hash: Set("$scrypt$ln=14,r=16,p=1$c2FsdA$aGFzaA".to_owned()),
            created_at: Set(TEST_NOW),
            changed_at: Set(TEST_NOW),
        };
        password.insert(txn.conn()).await.expect("a password");
        let connection = connection::ActiveModel {
            id: Set(SystemIds.next()),
            person_id: Set(id),
            provider: Set("facebook".to_owned()),
            subject: Set(format!("facebook-{id}")),
            scope: Set(None),
            access_token: Set(None),
            refresh_token: Set(None),
            id_token: Set(None),
            access_ends_at: Set(None),
            refresh_ends_at: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        connection.insert(txn.conn()).await.expect("a connection");
        let secret =
            ever_pinler_core::secret::Secret::new("made-up-sign-in-secret-of-the-tests-00");
        let keys = DerivedKeys::new(&secret).expect("keys");
        let client = Client::default();
        let opening = Opening {
            id: SystemIds.next(),
            person,
            remembered: true,
            now: TEST_NOW,
            client: &client,
        };
        sessions::open(&txn, &keys, opening)
            .await
            .expect("a session");
        txn.commit().await.expect("kept");
        person
    }

    /// Whether the address is proven, and how many passwords, connections and sessions the person has.
    async fn state(&self, person: PersonId) -> (bool, u64, u64, u64) {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let conn = txn.conn();
        let row = person::Entity::find_by_id(person.uuid()).one(conn).await;
        let proven = row.expect("read").expect("the person").email_proven;
        let passwords = password::Entity::find()
            .filter(password::Column::PersonId.eq(person.uuid()))
            .count(conn)
            .await
            .expect("counted");
        let connections = connection::Entity::find()
            .filter(connection::Column::PersonId.eq(person.uuid()))
            .count(conn)
            .await
            .expect("counted");
        let sessions = session::Entity::find()
            .filter(session::Column::PersonId.eq(person.uuid()))
            .count(conn)
            .await
            .expect("counted");
        (proven, passwords, connections, sessions)
    }

    async fn prove_and_take_back(&self, person: PersonId) -> bool {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let proven = prove(&txn, person, TEST_NOW).await.expect("proven");
        if proven {
            take_back(&txn, person).await.expect("taken back");
        }
        txn.commit().await.expect("kept");
        proven
    }
}

/// The plan of 025: the owner who opens a mail link takes the address back from whoever registered it, with every
/// way in that person set up.
#[tokio::test]
async fn an_address_taken_back_keeps_no_way_in_of_the_other() {
    let bench = Bench::new().await;
    let person = bench.registered_by_another().await;
    assert_eq!(bench.state(person).await, (false, 1, 1, 1));
    assert!(bench.prove_and_take_back(person).await);
    assert_eq!(bench.state(person).await, (true, 0, 0, 0));
    assert!(!bench.prove_and_take_back(person).await, "proven once");
}

/// Of two proofs at the same moment, one proves the address; the other waits for it and finds it proven.
#[tokio::test]
async fn of_two_proofs_at_the_same_moment_one_proves() {
    let bench = Bench::new().await;
    let person = bench.registered_by_another().await;
    let both = [
        bench.prove_and_take_back(person),
        bench.prove_and_take_back(person),
    ];
    let proven = join_all(both).await;
    assert_eq!(proven.iter().filter(|proven| **proven).count(), 1);
    assert_eq!(bench.state(person).await, (true, 0, 0, 0));
}
