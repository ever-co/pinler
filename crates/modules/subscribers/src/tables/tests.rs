// SPDX-License-Identifier: Apache-2.0
//! What the tables hold and refuse, and that no workspace sees the people of another.

use ever_pinler_approvals_api::PersonMark;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::{ContactId, IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule, changes_let_through};
use ever_pinler_db::{DbErr, TableDecl, TenantTxn};
use ever_pinler_module_api::Module as _;
use ever_pinler_subscribers_api::{AudiencePurpose, MembershipState, SignupOutcome, WithdrawnHow};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::Iterable as _;
use sea_orm::entity::prelude::*;
use serde_json::json;
use time::Duration;

use super::kinds::{
    ConsentKind, Environment, Method, OptIn, StoredOutcome, StoredPurpose, StoredState,
};
use super::{
    audience, audience_route, confirm_route, consent_approval, consent_detail, consent_event,
    consent_text, declared, key_route, membership, request, signup_key, signup_key_audience,
};
use crate::SubscribersModule;

pub(crate) async fn database() -> TestDatabase {
    TestDatabase::migrated(SubscribersModule.migrations()).await
}

pub(crate) async fn first_workspace(database: &TestDatabase) -> TenantTxn {
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    txn.expect("a transaction")
}

pub(crate) fn somebody() -> Json {
    serde_json::to_value(Actor::LocalOwner).expect("JSON")
}

/// 32 bytes no other row has.
pub(crate) fn a_digest() -> Vec<u8> {
    [SystemIds.next(), SystemIds.next()]
        .iter()
        .flat_map(|id| id.into_bytes())
        .collect()
}

fn here(txn: &TenantTxn) -> sea_orm::ActiveValue<Uuid> {
    Set(txn.scope().workspace().uuid())
}

/// A newsletter people confirm.
pub(crate) fn an_audience(txn: &TenantTxn, slug: &str) -> audience::ActiveModel {
    audience::ActiveModel {
        workspace_id: here(txn),
        id: Set(SystemIds.next()),
        project_id: Set(Uuid::from_u128(7)),
        public_id: Set(SystemIds.next().to_string()),
        slug: Set(slug.to_owned()),
        name: Set("Product news".to_owned()),
        product: Set(None),
        purpose: Set(StoredPurpose::Newsletter),
        environment: Set(Environment::Live),
        language: Set("en".to_owned()),
        opt_in: Set(OptIn::Double),
        opt_in_by: Set(somebody()),
        opt_in_at: Set(TEST_NOW),
        sender_id: Set(None),
        welcome: Set(false),
        public_count: Set(false),
        closed_at: Set(None),
        revision: Set(1),
        created_by: Set(somebody()),
        created_at: Set(TEST_NOW),
        changed_by: Set(somebody()),
        changed_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_text(txn: &TenantTxn, audience: Uuid, number: i32) -> consent_text::ActiveModel {
    consent_text::ActiveModel {
        workspace_id: here(txn),
        id: Set(SystemIds.next()),
        audience_id: Set(audience),
        language: Set("en".to_owned()),
        number: Set(number),
        text: Set("Yes, send me the product news.".to_owned()),
        created_by: Set(somebody()),
        created_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_yes(txn: &TenantTxn, text: Uuid) -> consent_approval::ActiveModel {
    consent_approval::ActiveModel {
        workspace_id: here(txn),
        id: Set(SystemIds.next()),
        text_id: Set(text),
        by: Set(somebody()),
        at: Set(TEST_NOW),
        withdraws: Set(None),
    }
}

/// Somebody who signed up and did not confirm yet.
pub(crate) fn a_member(txn: &TenantTxn, audience: Uuid, contact: Uuid) -> membership::ActiveModel {
    membership::ActiveModel {
        workspace_id: here(txn),
        id: Set(SystemIds.next()),
        project_id: Set(Uuid::from_u128(7)),
        audience_id: Set(audience),
        contact_id: Set(contact),
        list_address: Set(Some("ines@acme.example".to_owned())),
        list_name: Set(Some("Ines Vogel".to_owned())),
        test: Set(false),
        state: Set(StoredState::Pending),
        state_before: Set(None),
        since: Set(TEST_NOW),
        language: Set(None),
        tags: Set(vec!["beta".to_owned()]),
        intent: Set(None),
        edition: Set(None),
        source_site: Set(None),
        source_form: Set(None),
        first_subscribed_at: Set(None),
        confirmed_at: Set(None),
        unsubscribed_at: Set(None),
        unsubscribe_reason: Set(None),
        welcome_at: Set(None),
        external_ref: Set(None),
        created_at: Set(TEST_NOW),
        changed_at: Set(TEST_NOW),
    }
}

/// The sign-up of somebody who has no membership yet.
pub(crate) fn a_signup(txn: &TenantTxn, person: Uuid) -> consent_event::ActiveModel {
    consent_event::ActiveModel {
        workspace_id: here(txn),
        id: Set(SystemIds.next()),
        project_id: Set(Uuid::from_u128(7)),
        audience_id: Set(Some(Uuid::from_u128(8))),
        membership_id: Set(None),
        person: Set(person),
        kind: Set(ConsentKind::Signup),
        at: Set(TEST_NOW),
        noted_at: Set(TEST_NOW),
        state: Set(None),
        outcome: Set(Some(StoredOutcome::Suppressed)),
        method: Set(Some(Method::Tick)),
        text_id: Set(None),
        set_at_start: Set(Some(false)),
        record_kind: Set(None),
        record_id: Set(None),
        record_version: Set(None),
        key_id: Set(None),
        signup_event_id: Set(None),
        actor: Set(somebody()),
    }
}

/// The confirmation of a sign-up.
fn a_confirmation(txn: &TenantTxn, signup: Uuid) -> consent_event::ActiveModel {
    consent_event::ActiveModel {
        membership_id: Set(Some(Uuid::from_u128(9))),
        kind: Set(ConsentKind::Confirmation),
        state: Set(Some(StoredState::Subscribed)),
        outcome: Set(None),
        method: Set(Some(Method::Link)),
        set_at_start: Set(None),
        signup_event_id: Set(Some(signup)),
        ..a_signup(txn, Uuid::from_u128(3))
    }
}

pub(crate) fn a_visit(txn: &TenantTxn, event: Uuid, contact: Uuid) -> consent_detail::ActiveModel {
    consent_detail::ActiveModel {
        workspace_id: here(txn),
        event_id: Set(event),
        contact_id: Set(contact),
        ip: Set(Some("192.0.2.7".to_owned())),
        user_agent: Set(None),
        page_host: Set(Some("pages.example".to_owned())),
        page_path: Set(Some("/news".to_owned())),
        came_from: Set(Some("directory.example".to_owned())),
        marks: Set(json!({ "source": "march-news" })),
        country: Set(Some("DE".to_owned())),
        submitted: Set(json!({})),
        reason: Set(None),
    }
}

pub(crate) fn a_link(
    txn: &TenantTxn,
    membership: Uuid,
    signup: Uuid,
) -> confirm_route::ActiveModel {
    confirm_route::ActiveModel {
        digest: Set(a_digest()),
        id: Set(SystemIds.next()),
        workspace_id: here(txn),
        membership_id: Set(membership),
        signup_event_id: Set(signup),
        created_at: Set(TEST_NOW),
        ends_at: Set(TEST_NOW + Duration::days(7)),
        used_at: Set(None),
    }
}

pub(crate) fn a_key(txn: &TenantTxn, name: &str) -> signup_key::ActiveModel {
    signup_key::ActiveModel {
        workspace_id: here(txn),
        id: Set(SystemIds.next()),
        project_id: Set(Uuid::from_u128(7)),
        name: Set(name.to_owned()),
        prefix: Set("pnl_sub_a1b2".to_owned()),
        environment: Set(Environment::Live),
        own_addresses: Set(false),
        allowed_origins: Set(Vec::new()),
        default_tags: Set(vec!["site".to_owned()]),
        fields: Set(json!({})),
        created_by: Set(somebody()),
        created_at: Set(TEST_NOW),
        ends_at: Set(None),
        revoked_by: Set(None),
        revoked_at: Set(None),
        last_used_at: Set(None),
    }
}

fn a_request(txn: &TenantTxn, name: &str) -> request::ActiveModel {
    request::ActiveModel {
        workspace_id: here(txn),
        caller_id: Set(Uuid::nil()),
        name: Set(name.to_owned()),
        content: Set(a_digest()),
        outcome: Set(Some(StoredOutcome::CreatedPending)),
        created_at: Set(TEST_NOW),
        keep_until: Set(TEST_NOW + Duration::days(30)),
    }
}

/// An audience with its text, somebody in it with their sign-up, and a key: a row in every table.
pub(crate) async fn add_rows(txn: &TenantTxn) -> Result<(), DbErr> {
    let conn = txn.conn();
    let audience = audience::ActiveModel {
        project_id: Set(SystemIds.next()),
        ..an_audience(txn, "news")
    };
    let audience = audience.insert(conn).await?;
    let route = audience_route::ActiveModel {
        public_id: Set(audience.public_id),
        workspace_id: here(txn),
        audience_id: Set(audience.id),
    };
    route.insert(conn).await?;
    let text = a_text(txn, audience.id, 1).insert(conn).await?;
    a_yes(txn, text.id).insert(conn).await?;
    let contact = SystemIds.next();
    let member = a_member(txn, audience.id, contact).insert(conn).await?;
    let mark = PersonMark::of(ContactId(contact)).uuid();
    let signup = a_signup(txn, mark).insert(conn).await?;
    a_visit(txn, signup.id, contact).insert(conn).await?;
    a_link(txn, member.id, signup.id).insert(conn).await?;
    let key = a_key(txn, "Our site").insert(conn).await?;
    let reached = signup_key_audience::ActiveModel {
        workspace_id: here(txn),
        key_id: Set(key.id),
        audience_id: Set(audience.id),
    };
    reached.insert(conn).await?;
    let route = key_route::ActiveModel {
        digest: Set(a_digest()),
        key_id: Set(key.id),
        workspace_id: here(txn),
    };
    route.insert(conn).await?;
    a_request(txn, "form:1:2").insert(conn).await?;
    Ok(())
}

#[tokio::test]
async fn no_workspace_sees_the_people_of_another() {
    let database = database().await;
    Probe::start(&database, add_rows).await.expect("no leak");
}

#[tokio::test]
async fn nothing_anybody_agreed_to_can_be_changed_by_the_server() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    add_rows(&txn).await.expect("a row in every table");
    let (frozen, others): (Vec<TableDecl>, Vec<TableDecl>) =
        declared().into_iter().partition(TableDecl::is_frozen);
    let names: Vec<&str> = frozen.iter().map(|table| table.name.as_str()).collect();
    let expected = [
        "subscribers_consent_texts",
        "subscribers_consent_approvals",
        "subscribers_consent_events",
    ];
    assert_eq!(names, expected);
    for table in &frozen {
        let let_through = changes_let_through(&txn, table).await;
        assert_eq!(let_through, Vec::<String>::new());
    }
    // The same question about a table that may change finds every column, so it does not answer "none" by itself.
    let mut others = others.iter();
    let details = others.find(|table| table.name.as_str() == "subscribers_consent_details");
    let let_through = changes_let_through(&txn, details.expect("the visits")).await;
    let columns = consent_detail::Column::iter().count();
    assert_eq!(let_through.len(), columns + 1);
}

#[tokio::test]
async fn a_project_calls_two_audiences_by_two_names() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let first = an_audience(&txn, "news").insert(txn.conn()).await;
    first.expect("the first");
    let second = broken_rule(&txn, an_audience(&txn, "news")).await;
    assert_eq!(second.as_deref(), Some("subscribers_audiences_one_slug"));
    let elsewhere = audience::ActiveModel {
        project_id: Set(Uuid::from_u128(8)),
        ..an_audience(&txn, "news")
    };
    assert_eq!(broken_rule(&txn, elsewhere).await, None);
}

#[tokio::test]
async fn an_audience_that_makes_no_sense_is_refused() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let nameless = audience::ActiveModel {
        name: Set(String::new()),
        ..an_audience(&txn, "news")
    };
    let rows = [
        (an_audience(&txn, "News"), "subscribers_audiences_slug"),
        (an_audience(&txn, "news-"), "subscribers_audiences_slug"),
        (nameless, "subscribers_audiences_name"),
    ];
    for (row, rule) in rows {
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
    let audience = SystemIds.next();
    let first = a_text(&txn, audience, 1).insert(txn.conn()).await;
    let first = first.expect("the first text");
    let german = consent_text::ActiveModel {
        language: Set("de".to_owned()),
        ..a_text(&txn, audience, 1)
    };
    assert_eq!(broken_rule(&txn, german).await, None);
    let same = broken_rule(&txn, a_text(&txn, audience, 1)).await;
    let rule = "subscribers_consent_texts_one_number";
    assert_eq!(same.as_deref(), Some(rule));
    let yes = a_yes(&txn, first.id)
        .insert(txn.conn())
        .await
        .expect("a yes");
    let taken_back = consent_approval::ActiveModel {
        withdraws: Set(Some(yes.id)),
        ..a_yes(&txn, first.id)
    };
    taken_back.insert(txn.conn()).await.expect("taken back");
    let twice = consent_approval::ActiveModel {
        withdraws: Set(Some(yes.id)),
        ..a_yes(&txn, first.id)
    };
    let rule = "subscribers_consent_approvals_taken_back_once";
    assert_eq!(broken_rule(&txn, twice).await.as_deref(), Some(rule));
}

#[tokio::test]
async fn a_person_is_in_an_audience_once_and_stands_somewhere_that_makes_sense() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let (audience, contact) = (SystemIds.next(), SystemIds.next());
    let first = a_member(&txn, audience, contact).insert(txn.conn()).await;
    first.expect("the first");
    let rule = "subscribers_memberships_one_each";
    let again = broken_rule(&txn, a_member(&txn, audience, contact)).await;
    assert_eq!(again.as_deref(), Some(rule));
    let in_another = a_member(&txn, SystemIds.next(), contact);
    assert_eq!(broken_rule(&txn, in_another).await, None);

    let other = || a_member(&txn, audience, SystemIds.next());
    let never_joined = membership::ActiveModel {
        state: Set(StoredState::Subscribed),
        ..other()
    };
    let left_never = membership::ActiveModel {
        state: Set(StoredState::Unsubscribed),
        ..other()
    };
    let from_itself = membership::ActiveModel {
        state_before: Set(Some(StoredState::Pending)),
        ..other()
    };
    let rows = [
        (never_joined, "subscribers_memberships_subscribed"),
        (left_never, "subscribers_memberships_left"),
        (from_itself, "subscribers_memberships_state_before"),
    ];
    for (row, rule) in rows {
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
}

#[tokio::test]
async fn a_sign_up_is_confirmed_once() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let signup = SystemIds.next();
    let first = a_confirmation(&txn, signup).insert(txn.conn()).await;
    first.expect("the first");
    let rule = "subscribers_consent_events_confirmed_once";
    let again = broken_rule(&txn, a_confirmation(&txn, signup)).await;
    assert_eq!(again.as_deref(), Some(rule));
    let next = a_confirmation(&txn, SystemIds.next());
    assert_eq!(broken_rule(&txn, next).await, None);

    let nowhere = consent_event::ActiveModel {
        audience_id: Set(None),
        ..a_confirmation(&txn, SystemIds.next())
    };
    let not_there = consent_event::ActiveModel {
        state: Set(Some(StoredState::Pending)),
        ..a_confirmation(&txn, SystemIds.next())
    };
    let without_outcome = consent_event::ActiveModel {
        outcome: Set(None),
        ..a_signup(&txn, SystemIds.next())
    };
    let half_a_record = consent_event::ActiveModel {
        record_kind: Set(Some("forms:form".to_owned())),
        ..a_signup(&txn, SystemIds.next())
    };
    let rows = [
        (nowhere, "subscribers_consent_events_confirmation"),
        (not_there, "subscribers_consent_events_confirmation"),
        (without_outcome, "subscribers_consent_events_outcome"),
        (half_a_record, "subscribers_consent_events_record"),
    ];
    for (row, rule) in rows {
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
}

#[tokio::test]
async fn what_stands_behind_a_question_mark_is_never_kept() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let rule = "subscribers_consent_details_page";
    for path in ["/news?mail=ines@acme.example", "/news#ines"] {
        let row = consent_detail::ActiveModel {
            page_path: Set(Some(path.to_owned())),
            ..a_visit(&txn, SystemIds.next(), SystemIds.next())
        };
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
}

#[tokio::test]
async fn a_key_and_a_link_are_kept_as_digests_alone() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let link = confirm_route::ActiveModel {
        digest: Set(b"the-link-itself".to_vec()),
        ..a_link(&txn, SystemIds.next(), SystemIds.next())
    };
    let rule = "subscribers_confirm_routes_digest";
    assert_eq!(broken_rule(&txn, link).await.as_deref(), Some(rule));
    let key = key_route::ActiveModel {
        digest: Set(b"pnl_sub_the-key-itself".to_vec()),
        key_id: Set(SystemIds.next()),
        workspace_id: here(&txn),
    };
    let rule = "subscribers_key_routes_digest";
    assert_eq!(broken_rule(&txn, key).await.as_deref(), Some(rule));
    let revoked_by_nobody = signup_key::ActiveModel {
        revoked_at: Set(Some(TEST_NOW)),
        ..a_key(&txn, "Our site")
    };
    let rule = "subscribers_signup_keys_revoked";
    let refused = broken_rule(&txn, revoked_by_nobody).await;
    assert_eq!(refused.as_deref(), Some(rule));
}

#[test]
fn a_value_is_stored_as_the_contract_writes_it() {
    for stored in StoredPurpose::iter() {
        let told = AudiencePurpose::from(stored);
        assert_eq!(json!(told), json!(stored.to_value()));
        assert_eq!(StoredPurpose::from(told), stored);
    }
    for stored in StoredState::iter() {
        let told = MembershipState::from(stored);
        assert_eq!(json!(told), json!(stored.to_value()));
        assert_eq!(StoredState::from(told), stored);
    }
    for stored in StoredOutcome::iter() {
        let told = SignupOutcome::from(stored);
        assert_eq!(json!(told), json!(stored.to_value()));
        assert_eq!(StoredOutcome::from(told), stored);
    }
    let ways = [
        WithdrawnHow::Link,
        WithdrawnHow::MailProgram,
        WithdrawnHow::Reply,
        WithdrawnHow::ByHand,
    ];
    for how in ways {
        assert_eq!(json!(how), json!(Method::from(how).to_value()));
    }
}
