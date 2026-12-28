// SPDX-License-Identifier: Apache-2.0
use std::collections::HashMap;

use axum::http::StatusCode;
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::Db;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::TEST_NOW;
use serde_json::json;
use url::Url;

use super::*;
use crate::IdentityModule;
use crate::passwords::sign_in;
use crate::sessions::Client;
use crate::settings::{IdentitySettings, variables};
use crate::surface::Admitted;
use crate::tables::person::{self, Kind};

const APP: &str = "http://localhost:4311";
/// "an old password", hashed by the library of the old product with a salt of hex text.
const OLD_HASH: &str = "00112233445566778899aabbccddeeff:d58a4b0a24050d1424e86b9c8f5d184ccfca470b1782e8fd7138c8ceefddee438620bacf238e6a20094774166ec37e3b4ee7b57f5594c3f03edb120affd4e8a9";

fn host(db: Db) -> TestHost {
    let values = [
        (
            "PINLER_AUTH_SECRET",
            "made-up-sign-in-secret-of-the-tests-00",
        ),
        ("PINLER_AUTH_SMTP_URL", "smtp://mail.example.test"),
        ("PINLER_AUTH_EMAIL_FROM", "Pinler <local@example.test>"),
        ("PINLER_AUTH_EMAIL_PASSWORD", "true"),
    ];
    let values: HashMap<String, String> = values
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(values)
        .declared(&variables())
        .expect("the settings");
    let public: Url = APP.parse().expect("an address");
    TestHost::new(db).env(env).public_url(public)
}

async fn add_person(db: &Db, address: &str) -> PersonId {
    let id = SystemIds.next();
    let row = person::ActiveModel {
        id: Set(id),
        kind: Set(Kind::Account),
        name: Set("Olga Old".to_owned()),
        email: Set(Some(address.to_owned())),
        email_proven: Set(true),
        picture: Set(None),
        personal_workspace_id: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    };
    let txn = db.plain_txn().await.expect("a transaction");
    row.insert(txn.conn()).await.expect("a person");
    txn.commit().await.expect("kept");
    PersonId(id)
}

fn old(person: PersonId, hash: &str) -> OldPassword {
    OldPassword {
        id: SystemIds.next(),
        person,
        hash: hash.to_owned(),
        created_at: TEST_NOW,
        changed_at: TEST_NOW,
    }
}

/// A password copied from the old product signs in with the same password; a row of no known form is refused.
#[tokio::test]
async fn a_copied_password_signs_in_as_before() {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let db = database.app().await;
    let olga = add_person(&db, "olga@example.test").await;
    let txn = db.plain_txn().await.expect("a transaction");
    copy_old_password(&txn, old(olga, OLD_HASH))
        .await
        .expect("copied");
    let refused = copy_old_password(&txn, old(olga, "plain text")).await;
    assert!(refused.is_err());
    txn.commit().await.expect("kept");
    let host = host(db);
    let cx = host.context(&IdentityModule);
    let sign_in_with = |password: &str| Admitted {
        body: json!({"email": "olga@example.test", "password": password})
            .as_object()
            .cloned()
            .expect("members"),
        settings: IdentitySettings::of(&cx),
        public: APP.parse().expect("an address"),
        sent_session: None,
    };
    let client = Client::default();
    let signed = sign_in(&cx, &sign_in_with("an old password"), &client).await;
    assert_eq!(signed.expect("signed in").status(), StatusCode::OK);
    let wrong = sign_in(&cx, &sign_in_with("another password"), &client).await;
    assert!(wrong.is_err());
}
