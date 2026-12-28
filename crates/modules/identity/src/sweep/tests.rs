// SPDX-License-Identifier: Apache-2.0
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::{TEST_NOW, is_old_sentence};
use sea_orm::Set;
use time::OffsetDateTime;

use super::*;
use crate::IdentityModule;
use crate::tables::link::LinkWord;
use crate::tables::person::Kind;

#[test]
fn a_failed_turn_says_what_it_said_before() {
    assert!(is_old_sentence(FAILED));
}

/// One row of every kind the sweep removes, ending at this moment.
async fn rows_ending_at(cx: &ModuleContext, ends_at: OffsetDateTime) {
    let txn = cx.db().plain_txn().await.expect("a transaction");
    let conn = txn.conn();
    let id = SystemIds.next();
    let somebody = person::ActiveModel {
        id: Set(id),
        kind: Set(Kind::Account),
        name: Set("Sam Sweep".to_owned()),
        email: Set(Some(format!("{id}@example.test"))),
        email_proven: Set(true),
        picture: Set(None),
        personal_workspace_id: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    };
    somebody.insert(conn).await.expect("a person");
    let began = ends_at - Duration::HOUR;
    let digest = [id.as_bytes().as_slice(), id.as_bytes().as_slice()].concat();
    let opened = session::ActiveModel {
        id: Set(SystemIds.next()),
        person_id: Set(id),
        token_digest: Set(digest.clone()),
        remembered: Set(true),
        network_address: Set(None),
        browser: Set(None),
        created_at: Set(began),
        ends_at: Set(ends_at),
    };
    opened.insert(conn).await.expect("a session");
    let sent = link::ActiveModel {
        id: Set(SystemIds.next()),
        kind: Set(LinkWord::Proof),
        token_digest: Set(digest.clone()),
        person_id: Set(Some(id)),
        email: Set(format!("{id}@example.test")),
        return_to: Set(None),
        created_at: Set(began),
        ends_at: Set(ends_at),
        used_at: Set(None),
    };
    sent.insert(conn).await.expect("a link");
    let gone_away = attempt::ActiveModel {
        id: Set(SystemIds.next()),
        state_digest: Set(digest.clone()),
        provider: Set("ever-id".to_owned()),
        purpose: Set(attempt::Purpose::SignIn),
        person_id: Set(None),
        session_id: Set(None),
        proof_key: Set(None),
        nonce: Set(None),
        return_to: Set("/".to_owned()),
        error_to: Set(None),
        created_at: Set(began),
        ends_at: Set(ends_at),
    };
    gone_away
        .insert(conn)
        .await
        .expect("a way to another server");
    let window = rate_window::ActiveModel {
        key: Set(digest),
        count: Set(1),
        began_at: Set(began),
        ends_at: Set(ends_at),
    };
    window.insert(conn).await.expect("a rate window");
    txn.commit().await.expect("kept");
}

/// How many sessions, links, ways to other servers and rate windows there are.
async fn counted(cx: &ModuleContext) -> [u64; 4] {
    let txn = cx.db().plain_txn().await.expect("a transaction");
    let conn = txn.conn();
    let sessions = session::Entity::find().count(conn).await.expect("sessions");
    let links = link::Entity::find().count(conn).await.expect("links");
    let attempts = attempt::Entity::find().count(conn).await.expect("ways");
    let windows = rate_window::Entity::find()
        .count(conn)
        .await
        .expect("windows");
    txn.commit().await.expect("read");
    [sessions, links, attempts, windows]
}

/// T847: a turn removes what ended more than a day ago and keeps what ended less, so a link opened an hour after its
/// end still answers that it ended.
#[tokio::test]
async fn a_turn_removes_what_ended_a_day_ago() {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let cx = host.context(&IdentityModule);
    rows_ending_at(&cx, TEST_NOW - Duration::DAY - Duration::SECOND).await;
    rows_ending_at(&cx, TEST_NOW - Duration::DAY).await;
    rows_ending_at(&cx, TEST_NOW - Duration::HOUR).await;
    rows_ending_at(&cx, TEST_NOW + Duration::HOUR).await;
    assert_eq!(counted(&cx).await, [4; 4]);
    sweep(&cx).await.expect("swept");
    assert_eq!(counted(&cx).await, [3; 4]);
    sweep(&cx).await.expect("a second turn finds nothing");
    assert_eq!(counted(&cx).await, [3; 4]);
}

/// A row says that a cookie opens nothing any more. An hour after the end of the cookie no server of the installation
/// would open it, however its clock goes, and the row says nothing new.
#[tokio::test]
async fn a_key_session_somebody_signed_out_of_is_forgotten_after_its_cookie_ended() {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let cx = host.context(&IdentityModule);
    let ends = [
        Duration::hours(8),
        Duration::ZERO,
        -Duration::HOUR,
        -Duration::HOUR - Duration::SECOND,
    ];
    let txn = cx.db().plain_txn().await.expect("a transaction");
    for (sign, after) in (1..).zip(ends) {
        let ended = ended_key_session::ActiveModel {
            digest: Set(vec![sign; 32]),
            ends_at: Set(TEST_NOW + after),
        };
        ended.insert(txn.conn()).await.expect("a key session");
    }
    txn.commit().await.expect("kept");
    sweep(&cx).await.expect("swept");
    let txn = cx.db().plain_txn().await.expect("a transaction");
    let kept = ended_key_session::Entity::find()
        .order_by_asc(ended_key_session::Column::Digest)
        .all(txn.conn())
        .await
        .expect("the rows");
    let signs: Vec<u8> = kept.iter().map(|row| row.digest[0]).collect();
    assert_eq!(signs, [1, 2, 3]);
}
