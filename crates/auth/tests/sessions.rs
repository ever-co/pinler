// SPDX-License-Identifier: Apache-2.0
//! Sessions: looked up on every request, open until their end, for a person with a proven address or a visitor.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_auth::native::SessionCheck;
use ever_pinler_auth::settings::{AuthSettings, Installation};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::PersonId;
use ever_pinler_core::secret::Secret;
use ever_pinler_identity_api::testing::{FakeIdentity, person, visitor};
use ever_pinler_identity_api::{
    EndedKeySession, PersonCard, PersonKind, Session, SessionDigest, Sessions,
};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use time::{Duration, OffsetDateTime};

const SECRET: &str = "made-up-sign-in-secret-of-the-tests-00";
const VALUE: &str = "made-up-session-value-of-the-tests-0000000";

/// The sessions of the fake, counting their reads, and failing when asked to.
struct Store {
    identity: FakeIdentity,
    reads: AtomicUsize,
    failing: bool,
}

impl Store {
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Sessions for Store {
    async fn find(&self, call: &Call, digest: SessionDigest) -> Answer<Option<Session>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.failing {
            return Err(CallError::retry(
                "unavailable",
                "the store of the test does not answer",
            ));
        }
        Sessions::find(&self.identity, call, digest).await
    }

    async fn end_key_session(&self, call: &Call, ended: EndedKeySession) -> Answer<Nothing> {
        self.identity.end_key_session(call, ended).await
    }

    async fn key_session_has_ended(&self, call: &Call, digest: SessionDigest) -> Answer<bool> {
        self.identity.key_session_has_ended(call, digest).await
    }
}

fn settings(pairs: &[(&str, &str)]) -> AuthSettings {
    let source: HashMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    AuthSettings::read(&source, Installation::Hosted).expect("it starts")
}

fn signing_in(secret: &str) -> AuthSettings {
    settings(&[
        ("PINLER_AUTH_URL", "https://pinler.example.test"),
        ("PINLER_AUTH_SECRET", secret),
        ("PINLER_AUTH_SMTP_URL", "smtp://mail.example.test:25"),
        ("PINLER_AUTH_EMAIL_FROM", "Pinler <local@example.test>"),
    ])
}

fn store(failing: bool) -> Arc<Store> {
    Arc::new(Store {
        identity: FakeIdentity::new(),
        reads: AtomicUsize::new(0),
        failing,
    })
}

fn digest_under(secret: &str) -> SessionDigest {
    let keys = DerivedKeys::new(&Secret::new(secret)).expect("keys");
    keys.session_digest(VALUE).expect("a digest")
}

fn sign_in(store: &Store, person: &PersonCard) -> OffsetDateTime {
    store.identity.add_person(person.clone());
    let ends_at = TEST_NOW + Duration::HOUR;
    store.identity.add_session(
        digest_under(SECRET),
        person.id,
        TEST_NOW - Duration::HOUR,
        ends_at,
    );
    ends_at
}

async fn check_at(
    sessions: &SessionCheck,
    value: &str,
    now: OffsetDateTime,
) -> Answer<Option<PersonId>> {
    let [workspace, _] = two_workspaces();
    let found = sessions
        .check(&call_in(&workspace), &Secret::new(value), now)
        .await?;
    Ok(found.map(|session| session.person.id))
}

async fn check(sessions: &SessionCheck, value: &str) -> Option<PersonId> {
    check_at(sessions, value, TEST_NOW)
        .await
        .expect("the store answers")
}

#[tokio::test]
async fn a_session_holds_until_its_end_and_is_read_on_every_request() {
    let store = store(false);
    let owner = person(1);
    let ends_at = sign_in(&store, &owner);
    let sessions = SessionCheck::new(&signing_in(SECRET), store.clone());
    let at = |seconds: i64| ends_at + Duration::seconds(seconds);
    let found = |answer: Answer<Option<PersonId>>| answer.expect("the store answers");
    assert_eq!(
        found(check_at(&sessions, VALUE, at(-1)).await),
        Some(owner.id)
    );
    assert_eq!(
        found(check_at(&sessions, VALUE, at(0)).await),
        Some(owner.id)
    );
    assert_eq!(found(check_at(&sessions, VALUE, at(1)).await), None);
    assert_eq!(store.reads(), 3);
}

#[tokio::test]
async fn an_unknown_session_and_a_person_without_a_proven_address_count_as_none() {
    let store = store(false);
    let sessions = SessionCheck::new(&signing_in(SECRET), store.clone());
    assert_eq!(check(&sessions, VALUE).await, None);

    let unproven = PersonCard {
        kind: PersonKind::Account {
            email_proven: false,
        },
        ..person(2)
    };
    sign_in(&store, &unproven);
    assert_eq!(check(&sessions, VALUE).await, None);
}

#[tokio::test]
async fn a_visitor_has_a_session() {
    let store = store(false);
    let guest = visitor(1);
    sign_in(&store, &guest);
    let sessions = SessionCheck::new(&signing_in(SECRET), store.clone());
    assert_eq!(check(&sessions, VALUE).await, Some(guest.id));
}

#[tokio::test]
async fn without_a_sign_in_method_every_session_is_refused_without_a_read() {
    let store = store(false);
    sign_in(&store, &person(1));
    let without_methods = settings(&[
        (
            "PINLER_API_KEYS",
            r#"{"acme":"acme-operator-key-made-up-for-tests-000"}"#,
        ),
        ("PINLER_AUTH_SECRET", SECRET),
    ]);
    let sessions = SessionCheck::new(&without_methods, store.clone());
    assert_eq!(check(&sessions, VALUE).await, None);
    assert_eq!(store.reads(), 0);
}

#[tokio::test]
async fn a_value_without_the_form_of_a_session_costs_no_read() {
    let store = store(false);
    sign_in(&store, &person(1));
    let sessions = SessionCheck::new(&signing_in(SECRET), store.clone());
    assert_eq!(check(&sessions, &"a".repeat(31)).await, None);
    assert_eq!(
        check(&sessions, "a session value with spaces in it, made up").await,
        None
    );
    assert_eq!(store.reads(), 0);
}

#[tokio::test]
async fn a_store_that_does_not_answer_is_an_error_and_never_none() {
    let sessions = SessionCheck::new(&signing_in(SECRET), store(true));
    assert!(check_at(&sessions, VALUE, TEST_NOW).await.is_err());
}

#[tokio::test]
async fn a_new_sign_in_secret_ends_every_session() {
    let store = store(false);
    sign_in(&store, &person(1));
    let other = "another-made-up-sign-in-secret-000000";
    let sessions = SessionCheck::new(&signing_in(other), store.clone());
    assert_eq!(check(&sessions, VALUE).await, None);
}
