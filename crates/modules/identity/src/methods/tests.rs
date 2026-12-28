// SPDX-License-Identifier: Apache-2.0
use ever_pinler_core::id::{IdGenerator as _, PersonId, SystemIds};
use ever_pinler_db::Db;
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use serde_json::json;

use super::*;
use crate::IdentityModule;
use crate::tables::person::Kind;

fn way(id: &str, provider: &str) -> Method {
    Method {
        id: id.to_owned(),
        provider: provider.to_owned(),
    }
}

fn open(ever_id: bool, magic_link: bool, social: &[&str]) -> SignInMethods {
    SignInMethods {
        ever_id,
        email_password: true,
        magic_link,
        social: social.iter().map(|one| (*one).to_owned()).collect(),
    }
}

fn may_go(methods: &[Method], open: &SignInMethods) -> Vec<bool> {
    let described = described(methods.to_vec(), open);
    described.into_iter().map(|one| one.may_go).collect()
}

/// Recorded in `identity/no-mail.json`: with no link in a mail, the last way that works here stays.
#[test]
fn without_a_mail_link_the_last_working_way_stays() {
    let here = open(true, false, &["github"]);
    assert_eq!(may_go(&[way("1", "ever-id")], &here), [false]);
    let both = [way("1", "ever-id"), way("2", "github")];
    assert_eq!(may_go(&both, &here), [true, true]);
    assert_eq!(may_go(&[way("2", "github")], &here), [false]);
}

/// Recorded in `identity/providers.json`: a link in a mail is a way in of its own, and a password never goes here.
#[test]
fn a_mail_link_lets_the_last_way_go_but_never_a_password() {
    let here = open(true, true, &["google"]);
    assert_eq!(may_go(&[way("4", "ever-id")], &here), [true]);
    assert_eq!(may_go(&[way("6", PASSWORD)], &here), [false]);
}

/// A way that no longer works here does not count as one that stays.
#[test]
fn a_way_switched_off_does_not_count() {
    let here = open(true, false, &[]);
    let both = [way("1", "ever-id"), way("2", "github")];
    assert_eq!(may_go(&both, &here), [false, true]);
}

#[test]
fn an_id_is_a_text_of_one_to_128_signs() {
    let long = "m".repeat(129);
    let refused = [None, Some(json!("")), Some(json!(7)), Some(json!(long))];
    for id in refused {
        let checked = checked_id(id.as_ref()).map_err(|problem| problem.message);
        assert_eq!(
            checked,
            Err("Supply a sign-in method identifier.".to_owned())
        );
    }
    let id = json!("m".repeat(128));
    assert_eq!(checked_id(Some(&id)).map(str::len), Ok(128));
}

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

    async fn person(&self, proven: bool) -> PersonId {
        let id = SystemIds.next();
        let row = person::ActiveModel {
            id: Set(id),
            kind: Set(Kind::Account),
            name: Set("Ada Example".to_owned()),
            email: Set(Some(format!("{id}@example.test"))),
            email_proven: Set(proven),
            picture: Set(None),
            personal_workspace_id: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        let txn = self.db.plain_txn().await.expect("a transaction");
        row.insert(txn.conn()).await.expect("a person");
        txn.commit().await.expect("kept");
        PersonId(id)
    }

    async fn connect(&self, person: PersonId, provider: &str) -> String {
        let id = SystemIds.next();
        let row = connection::ActiveModel {
            id: Set(id),
            person_id: Set(person.uuid()),
            provider: Set(provider.to_owned()),
            subject: Set(format!("{provider}-{id}")),
            scope: Set(None),
            access_token: Set(None),
            refresh_token: Set(None),
            id_token: Set(None),
            access_ends_at: Set(None),
            refresh_ends_at: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        let txn = self.db.plain_txn().await.expect("a transaction");
        row.insert(txn.conn()).await.expect("a connection");
        txn.commit().await.expect("kept");
        id.to_string()
    }

    async fn ways(&self, person: PersonId) -> Vec<String> {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let methods = of_person(&txn, person).await.expect("the ways in");
        methods.into_iter().map(|one| one.provider).collect()
    }

    async fn disconnect(
        &self,
        person: PersonId,
        id: &str,
        open: &SignInMethods,
    ) -> Result<(), String> {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let done = super::disconnect(&txn, person, id, open)
            .await
            .expect("an answer");
        txn.commit().await.expect("kept");
        done.map_err(|problem| problem.message)
    }
}

#[tokio::test]
async fn a_way_goes_until_the_last_one_that_works() {
    let bench = Bench::new().await;
    let here = open(true, false, &["github"]);
    let ada = bench.person(true).await;
    let ever_id = bench.connect(ada, "ever-id").await;
    let github = bench.connect(ada, "github").await;
    assert_eq!(bench.ways(ada).await, ["ever-id", "github"]);
    assert_eq!(bench.disconnect(ada, &ever_id, &here).await, Ok(()));
    let last = bench.disconnect(ada, &github, &here).await;
    assert_eq!(last, Err("Keep one available sign-in method.".to_owned()));
    let unknown = bench.disconnect(ada, "no-such-method", &here).await;
    assert_eq!(
        unknown,
        Err("This sign-in method was not found.".to_owned())
    );
    assert_eq!(bench.ways(ada).await, ["github"]);
}

#[tokio::test]
async fn nobody_takes_away_a_way_of_somebody_else() {
    let bench = Bench::new().await;
    let here = open(true, true, &["github"]);
    let ada = bench.person(true).await;
    let ben = bench.person(true).await;
    let of_ben = bench.connect(ben, "github").await;
    let refused = bench.disconnect(ada, &of_ben, &here).await;
    assert_eq!(
        refused,
        Err("This sign-in method was not found.".to_owned())
    );
    let unproven = bench.person(false).await;
    let refused = bench.disconnect(unproven, &of_ben, &here).await;
    assert_eq!(
        refused,
        Err("Sign in with your verified account.".to_owned())
    );
    assert_eq!(bench.ways(ben).await, ["github"]);
}

/// Two requests at once, each for one of the last two ways in: the second waits for the first and then finds a
/// single way, which stays.
#[tokio::test]
async fn two_removals_at_once_leave_one_way() {
    let bench = Bench::new().await;
    let here = open(true, false, &["github"]);
    let ada = bench.person(true).await;
    let ever_id = bench.connect(ada, "ever-id").await;
    let github = bench.connect(ada, "github").await;
    let (first, second) = tokio::join!(
        bench.disconnect(ada, &ever_id, &here),
        bench.disconnect(ada, &github, &here),
    );
    let done = [first.is_ok(), second.is_ok()];
    assert_eq!(
        done.iter().filter(|one| **one).count(),
        1,
        "{first:?} {second:?}"
    );
    assert_eq!(bench.ways(ada).await.len(), 1);
}
