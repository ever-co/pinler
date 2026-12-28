// SPDX-License-Identifier: Apache-2.0

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::testing::{TestDatabase, broken_rule, remove_workspace};
use ever_pinler_db::{DbErr, TableDecl, Txn};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::{TEST_NOW, misplaced_columns, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{Iterable as _, sea_query::ColumnType};
use time::Duration;

use super::{
    attempt, connection, declared, demo_state, ended_key_session, link, password, person,
    rate_window, session, visitor_start,
};
use crate::IdentityModule;

async fn database() -> TestDatabase {
    TestDatabase::migrated(IdentityModule.migrations()).await
}

async fn begin(database: &TestDatabase) -> Txn {
    let txn = database.app().await.plain_txn().await;
    txn.expect("a transaction")
}

/// Bytes nobody else has, in the length of a digest.
fn a_digest() -> Vec<u8> {
    let [first, second] = [SystemIds.next(), SystemIds.next()];
    [first.into_bytes(), second.into_bytes()].concat()
}

fn a_visitor() -> person::ActiveModel {
    person::ActiveModel {
        id: Set(SystemIds.next()),
        kind: Set(person::Kind::Visitor),
        name: Set("Visitor".to_owned()),
        email: Set(None),
        email_proven: Set(false),
        picture: Set(None),
        personal_workspace_id: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

fn an_account() -> person::ActiveModel {
    person::ActiveModel {
        kind: Set(person::Kind::Account),
        email: Set(Some(format!("{}@example.com", SystemIds.next()))),
        email_proven: Set(true),
        ..a_visitor()
    }
}

fn a_password(person: Uuid) -> password::ActiveModel {
    password::ActiveModel {
        id: Set(SystemIds.next()),
        person_id: Set(person),
        hash: Set("$scrypt$ln=14,r=16,p=1$bWFkZSB1cA$bWFkZSB1cA".to_owned()),
        created_at: Set(TEST_NOW),
        changed_at: Set(TEST_NOW),
    }
}

fn a_connection(person: Uuid) -> connection::ActiveModel {
    connection::ActiveModel {
        id: Set(SystemIds.next()),
        person_id: Set(person),
        provider: Set("ever-id".to_owned()),
        subject: Set(SystemIds.next().to_string()),
        scope: Set(None),
        access_token: Set(Some(a_digest())),
        refresh_token: Set(None),
        id_token: Set(None),
        access_ends_at: Set(None),
        refresh_ends_at: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

fn a_session(person: Uuid) -> session::ActiveModel {
    session::ActiveModel {
        id: Set(SystemIds.next()),
        person_id: Set(person),
        token_digest: Set(a_digest()),
        remembered: Set(true),
        network_address: Set(None),
        browser: Set(None),
        created_at: Set(TEST_NOW),
        ends_at: Set(TEST_NOW + Duration::hours(8)),
    }
}

fn a_link(person: Uuid) -> link::ActiveModel {
    link::ActiveModel {
        id: Set(SystemIds.next()),
        kind: Set(link::LinkWord::Proof),
        token_digest: Set(a_digest()),
        person_id: Set(Some(person)),
        email: Set("ada@example.com".to_owned()),
        return_to: Set(None),
        created_at: Set(TEST_NOW),
        ends_at: Set(TEST_NOW + Duration::hours(1)),
        used_at: Set(None),
    }
}

fn an_attempt_to_connect(person: Uuid, session: Uuid) -> attempt::ActiveModel {
    attempt::ActiveModel {
        id: Set(SystemIds.next()),
        state_digest: Set(a_digest()),
        provider: Set("google".to_owned()),
        purpose: Set(attempt::Purpose::Connect),
        person_id: Set(Some(person)),
        session_id: Set(Some(session)),
        proof_key: Set(None),
        nonce: Set(None),
        return_to: Set("/account/sign-in".to_owned()),
        error_to: Set(None),
        created_at: Set(TEST_NOW),
        ends_at: Set(TEST_NOW + Duration::minutes(10)),
    }
}

fn a_start(person: Uuid) -> visitor_start::ActiveModel {
    visitor_start::ActiveModel {
        id: Set(SystemIds.next()),
        person_id: Set(person),
        visitor_workspace_id: Set(two_workspaces()[0].id.uuid()),
        network_key: Set(a_digest()),
        challenge: Set(SystemIds.next().into_bytes().to_vec()),
        projects_taken: Set(0),
        runs_taken: Set(0),
        created_at: Set(TEST_NOW),
        ends_at: Set(TEST_NOW + Duration::days(7)),
    }
}

/// A person with a row in every table about them.
async fn add_one_of_each(txn: &Txn) -> Result<Uuid, DbErr> {
    let person = an_account().insert(txn.conn()).await?.id;
    a_password(person).insert(txn.conn()).await?;
    a_connection(person).insert(txn.conn()).await?;
    let session = a_session(person).insert(txn.conn()).await?.id;
    a_link(person).insert(txn.conn()).await?;
    let attempt = an_attempt_to_connect(person, session);
    attempt.insert(txn.conn()).await?;
    a_start(person).insert(txn.conn()).await?;
    Ok(person)
}

#[tokio::test]
async fn everything_about_a_person_goes_with_them() {
    let database = database().await;
    let txn = begin(&database).await;
    let person = add_one_of_each(&txn).await.expect("a person");
    let gone = person::Entity::delete_by_id(person).exec(txn.conn()).await;
    assert_eq!(gone.expect("an answer").rows_affected, 1);
    let left = [
        password::Entity::find().count(txn.conn()).await,
        connection::Entity::find().count(txn.conn()).await,
        session::Entity::find().count(txn.conn()).await,
        link::Entity::find().count(txn.conn()).await,
        attempt::Entity::find().count(txn.conn()).await,
        visitor_start::Entity::find().count(txn.conn()).await,
    ];
    for count in left {
        assert_eq!(count.expect("a number"), 0);
    }
}

#[tokio::test]
async fn a_person_stays_when_their_workspace_goes() {
    let database = database().await;
    let workspace = two_workspaces()[0].id;
    let txn = database.owner().await.txn().await.expect("a transaction");
    let person = person::ActiveModel {
        personal_workspace_id: Set(Some(workspace.uuid())),
        ..a_visitor()
    };
    let person = person.insert(txn.conn()).await.expect("a person").id;
    a_start(person).insert(txn.conn()).await.expect("a start");
    let filled = demo_state::ActiveModel {
        workspace_id: Set(workspace.uuid()),
        filled_at: Set(TEST_NOW),
    };
    filled.insert(txn.conn()).await.expect("the demo");

    let gone = remove_workspace(&txn, workspace).await;
    gone.expect("nothing in the way");
    let left = person::Entity::find_by_id(person).one(txn.conn()).await;
    let left = left.expect("an answer").expect("the person");
    assert_eq!(left.personal_workspace_id, None);
    let starts = visitor_start::Entity::find().count(txn.conn()).await;
    assert_eq!(starts.expect("a number"), 0);
    let demos = demo_state::Entity::find().count(txn.conn()).await;
    assert_eq!(demos.expect("a number"), 0);
}

/// A change to a row, and the rule that refuses it then.
type Case<A> = (fn(&mut A), Option<&'static str>);

/// What the rules of a table make of a row and of its copies with one change each.
async fn check<A: ActiveModelTrait + std::fmt::Debug>(txn: &Txn, row: A, cases: &[Case<A>]) {
    for (change, rule) in cases {
        let mut changed = row.clone();
        change(&mut changed);
        let shown = format!("{changed:?}");
        let found = broken_rule(txn, changed).await;
        assert_eq!(found.as_deref(), *rule, "{shown}");
    }
}

#[tokio::test]
async fn the_database_refuses_what_is_nobody() {
    let database = database().await;
    let txn = begin(&database).await;
    check(
        &txn,
        an_account(),
        &[
            (|_| {}, None),
            (|row| row.email = Set(None), Some("identity_people_email")),
            (
                |row| row.email = Set(Some("Ada@example.com".to_owned())),
                Some("identity_people_email"),
            ),
        ],
    )
    .await;
    check(
        &txn,
        a_visitor(),
        &[
            (|_| {}, None),
            (
                |row| row.email = Set(Some("ada@example.com".to_owned())),
                Some("identity_people_email"),
            ),
            (
                |row| row.email_proven = Set(true),
                Some("identity_people_proven"),
            ),
        ],
    )
    .await;
    let known = an_account();
    known.clone().insert(txn.conn()).await.expect("a person");
    let second = person::ActiveModel {
        id: Set(SystemIds.next()),
        ..known
    };
    let rule = broken_rule(&txn, second).await;
    assert_eq!(rule.as_deref(), Some("identity_people_email_key"));
}

#[tokio::test]
async fn the_database_refuses_a_plain_password_and_a_second_owner_of_an_identity() {
    let database = database().await;
    let txn = begin(&database).await;
    let person = an_account().insert(txn.conn()).await.expect("a person").id;
    check(
        &txn,
        a_password(person),
        &[
            (|_| {}, None),
            (
                |row| row.hash = Set("correct horse battery staple".to_owned()),
                Some("identity_passwords_hash"),
            ),
        ],
    )
    .await;

    let known = a_connection(person);
    known
        .clone()
        .insert(txn.conn())
        .await
        .expect("a connection");
    let other = an_account().insert(txn.conn()).await.expect("a person").id;
    let taken = connection::ActiveModel {
        id: Set(SystemIds.next()),
        person_id: Set(other),
        ..known
    };
    let rule = broken_rule(&txn, taken).await;
    assert_eq!(rule.as_deref(), Some("identity_connections_identity"));
}

#[tokio::test]
async fn the_database_refuses_what_opens_nothing() {
    let database = database().await;
    let txn = begin(&database).await;
    let person = an_account().insert(txn.conn()).await.expect("a person").id;
    let session = a_session(person).insert(txn.conn()).await;
    let session = session.expect("a session").id;
    check(
        &txn,
        a_session(person),
        &[
            (|_| {}, None),
            (
                |row| row.token_digest = Set(b"a token".to_vec()),
                Some("identity_sessions_digest"),
            ),
            (
                |row| row.ends_at = Set(TEST_NOW),
                Some("identity_sessions_end"),
            ),
        ],
    )
    .await;
    let ended = ended_key_session::ActiveModel {
        digest: Set(a_digest()),
        ends_at: Set(TEST_NOW),
    };
    check(
        &txn,
        ended,
        &[
            (|_| {}, None),
            (
                |row| row.digest = Set(b"a sealed cookie".to_vec()),
                Some("identity_ended_key_sessions_digest"),
            ),
        ],
    )
    .await;
    check(
        &txn,
        a_link(person),
        &[
            (|_| {}, None),
            (|row| row.person_id = Set(None), Some("identity_links_kind")),
            (
                |row| {
                    row.kind = Set(link::LinkWord::SignIn);
                    row.person_id = Set(None);
                },
                None,
            ),
            (
                |row| row.token_digest = Set(b"a token".to_vec()),
                Some("identity_links_digest"),
            ),
            (
                |row| row.email = Set("Ada@example.com".to_owned()),
                Some("identity_links_email"),
            ),
        ],
    )
    .await;
    check(
        &txn,
        an_attempt_to_connect(person, session),
        &[
            (|_| {}, None),
            (|row| row.session_id = Set(None), None),
            (
                |row| row.person_id = Set(None),
                Some("identity_attempts_purpose"),
            ),
            (
                |row| row.purpose = Set(attempt::Purpose::SignIn),
                Some("identity_attempts_purpose"),
            ),
            (
                |row| row.state_digest = Set(b"a state".to_vec()),
                Some("identity_attempts_digest"),
            ),
        ],
    )
    .await;
}

#[tokio::test]
async fn the_database_refuses_counts_that_cannot_be() {
    let database = database().await;
    let txn = begin(&database).await;
    let person = a_visitor().insert(txn.conn()).await.expect("a person").id;
    check(
        &txn,
        a_start(person),
        &[
            (|_| {}, None),
            (
                |row| row.projects_taken = Set(-1),
                Some("identity_visitor_starts_counts"),
            ),
            (
                |row| row.runs_taken = Set(-1),
                Some("identity_visitor_starts_counts"),
            ),
            (
                |row| row.network_key = Set(b"192.0.2.7".to_vec()),
                Some("identity_visitor_starts_digests"),
            ),
        ],
    )
    .await;
    let window = rate_window::ActiveModel {
        key: Set(a_digest()),
        count: Set(1),
        began_at: Set(TEST_NOW),
        ends_at: Set(TEST_NOW + Duration::seconds(10)),
    };
    check(
        &txn,
        window,
        &[
            (|_| {}, None),
            (|row| row.count = Set(0), Some("identity_rate_windows_key")),
        ],
    )
    .await;
    let filled = demo_state::ActiveModel {
        workspace_id: Set(two_workspaces()[0].id.uuid()),
        filled_at: Set(TEST_NOW),
    };
    assert_eq!(broken_rule(&txn, filled).await, None);
}

/// Whether a column can hold words. A type this does not know counts as one that can.
const fn can_hold_text(kind: &ColumnType) -> bool {
    !matches!(
        kind,
        ColumnType::Uuid
            | ColumnType::VarBinary(_)
            | ColumnType::Boolean
            | ColumnType::Integer
            | ColumnType::TimestampWithTimeZone
    )
}

fn text_of<E: EntityTrait>(entity: E) -> Vec<String> {
    let table = entity.table_name();
    let columns = E::Column::iter();
    let text = columns.filter(|one| can_hold_text(one.def().get_column_type()));
    text.map(|one| format!("{table}.{}", sea_orm::IdenStatic::as_str(&one)))
        .collect()
}

/// A new column of text has to be added here, by somebody who has asked whether it can hold what opens something.
#[test]
fn no_column_of_text_holds_a_token() {
    let text = [
        text_of(person::Entity),
        text_of(password::Entity),
        text_of(connection::Entity),
        text_of(session::Entity),
        text_of(ended_key_session::Entity),
        text_of(link::Entity),
        text_of(attempt::Entity),
        text_of(visitor_start::Entity),
        text_of(rate_window::Entity),
        text_of(demo_state::Entity),
    ]
    .concat();
    let known = [
        "identity_people.kind",
        "identity_people.name",
        "identity_people.email",
        "identity_people.picture",
        "identity_passwords.hash",
        "identity_connections.provider",
        "identity_connections.subject",
        "identity_connections.scope",
        "identity_sessions.network_address",
        "identity_sessions.browser",
        "identity_links.kind",
        "identity_links.email",
        "identity_links.return_to",
        "identity_attempts.provider",
        "identity_attempts.purpose",
        "identity_attempts.return_to",
        "identity_attempts.error_to",
    ];
    assert_eq!(text, known);
}

/// Where each column of the old tables went.
const PLACES: &[(&str, &str)] = &[
    ("auth_users.id", "identity_people.id"),
    ("auth_users.name", "identity_people.name"),
    ("auth_users.email", "identity_people.email"),
    ("auth_users.email_verified", "identity_people.email_proven"),
    ("auth_users.image", "identity_people.picture"),
    ("auth_users.is_anonymous", "identity_people.kind"),
    ("auth_users.created_at", "identity_people.created_at"),
    ("auth_users.updated_at", "identity_people.updated_at"),
    ("anonymous_workspaces.id", "identity_visitor_starts.id"),
    (
        "anonymous_workspaces.user_id",
        "identity_visitor_starts.person_id",
    ),
    (
        "anonymous_workspaces.tenant",
        "identity_visitor_starts.visitor_workspace_id",
    ),
    (
        "anonymous_workspaces.client_key",
        "identity_visitor_starts.network_key",
    ),
    (
        "anonymous_workspaces.challenge",
        "identity_visitor_starts.challenge",
    ),
    (
        "anonymous_workspaces.projects_started",
        "identity_visitor_starts.projects_taken",
    ),
    (
        "anonymous_workspaces.runs_started",
        "identity_visitor_starts.runs_taken",
    ),
    (
        "anonymous_workspaces.created_at",
        "identity_visitor_starts.created_at",
    ),
    (
        "anonymous_workspaces.expires_at",
        "identity_visitor_starts.ends_at",
    ),
    ("auth_sessions.id", "identity_sessions.id"),
    ("auth_sessions.token", "identity_sessions.token_digest"),
    ("auth_sessions.user_id", "identity_sessions.person_id"),
    ("auth_sessions.expires_at", "identity_sessions.ends_at"),
    ("auth_sessions.created_at", "identity_sessions.created_at"),
    (
        "auth_sessions.updated_at",
        "none: a session never changes after its start",
    ),
    (
        "auth_sessions.ip_address",
        "identity_sessions.network_address",
    ),
    ("auth_sessions.user_agent", "identity_sessions.browser"),
    ("auth_accounts.id", "identity_connections.id"),
    ("auth_accounts.account_id", "identity_connections.subject"),
    ("auth_accounts.provider_id", "identity_connections.provider"),
    ("auth_accounts.user_id", "identity_connections.person_id"),
    (
        "auth_accounts.access_token",
        "identity_connections.access_token",
    ),
    (
        "auth_accounts.refresh_token",
        "identity_connections.refresh_token",
    ),
    ("auth_accounts.id_token", "identity_connections.id_token"),
    (
        "auth_accounts.access_token_expires_at",
        "identity_connections.access_ends_at",
    ),
    (
        "auth_accounts.refresh_token_expires_at",
        "identity_connections.refresh_ends_at",
    ),
    ("auth_accounts.scope", "identity_connections.scope"),
    ("auth_accounts.password", "identity_passwords.hash"),
    (
        "auth_accounts.created_at",
        "identity_connections.created_at",
    ),
    (
        "auth_accounts.updated_at",
        "identity_connections.updated_at",
    ),
    ("auth_verifications.id", "identity_links.id"),
    (
        "auth_verifications.identifier",
        "identity_links.token_digest",
    ),
    ("auth_verifications.value", "identity_links.email"),
    ("auth_verifications.expires_at", "identity_links.ends_at"),
    ("auth_verifications.created_at", "identity_links.created_at"),
    (
        "auth_verifications.updated_at",
        "none: a link is only marked as used",
    ),
    ("auth_rate_limits.id", "none: the key names a window"),
    ("auth_rate_limits.key", "identity_rate_windows.key"),
    ("auth_rate_limits.count", "identity_rate_windows.count"),
    (
        "auth_rate_limits.last_request",
        "identity_rate_windows.began_at",
    ),
];

#[test]
fn every_old_column_has_its_place() {
    let old = [
        "auth_users",
        "anonymous_workspaces",
        "auth_sessions",
        "auth_accounts",
        "auth_verifications",
        "auth_rate_limits",
    ];
    let new: Vec<_> = declared()
        .iter()
        .flat_map(TableDecl::column_names)
        .collect();
    assert_eq!(misplaced_columns(&old, PLACES, &new), Vec::<String>::new());
}
