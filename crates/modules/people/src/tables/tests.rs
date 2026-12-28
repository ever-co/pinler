// SPDX-License-Identifier: Apache-2.0
//! What the tables hold and refuse, and that no workspace sees or takes along the rows of another.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::{Probe, broken_rule};
use ever_pinler_module_api::{DataPlan as _, ExportSink, PlanError};
use ever_pinler_people_api as api;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::Iterable as _;
use serde::Serialize;
use serde_json::{Value, json};

use super::duplicate::{PairState, Reason, Reasons};
use super::fact::SeenAt;
use super::field::Choices;
use super::kinds::{
    AddressState, AllowsMail, Basis, FactState, RelationKind, SourceKind, ValueKind,
};
use super::source::By;
use super::*;
use crate::data::PeoplePlan;
use crate::known::tests::{begin, erased_elsewhere, id_of, running};

pub(crate) fn a_person(txn: &TenantTxn, contact: Uuid) -> person::ActiveModel {
    person::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        contact_id: Set(contact),
        address: Set(Some("mia@example.com".to_owned())),
        address_site: Set(Some("example.com".to_owned())),
        first_address: Set(Some("mia@example.com".to_owned())),
        host: Set(None),
        login: Set(None),
        link: Set(None),
        name: Set(Some("Mia Berg".to_owned())),
        first_name: Set(Some("Mia".to_owned())),
        last_name: Set(Some("Berg".to_owned())),
        name_form: Set(Some("mia berg".to_owned())),
        company: Set(None),
        company_id: Set(None),
        company_since: Set(None),
        phone: Set(None),
        country: Set(Some("DE".to_owned())),
        language: Set(Some("de".to_owned())),
        time_zone: Set(None),
        note: Set(None),
        own_fields: Set(person::OwnFields::default()),
        basis: Set(Basis::BusinessContact),
        source_kind: Set(SourceKind::Page),
        source_count: Set(1),
        address_state: Set(AddressState::NotChecked),
        address_checked_at: Set(None),
        test: Set(false),
        internal: Set(false),
        example: Set(false),
        search_form: Set("mia berg mia@example.com".to_owned()),
        last_heard_at: Set(None),
        last_written_at: Set(None),
        told_by: Set(Some(TEST_NOW.date())),
        merged_into: Set(None),
        joined_to: Set(None),
        removed_at: Set(None),
        check_segments_since: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_source(txn: &TenantTxn, project: Uuid, contact: Uuid) -> source::ActiveModel {
    source::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        subject: Set(Subject::Person),
        subject_id: Set(contact),
        kind: Set(SourceKind::Page),
        host: Set(Some("example.com".to_owned())),
        place: Set("https://example.com/team".to_owned()),
        link: Set(Some("https://example.com/team".to_owned())),
        basis: Set(Basis::BusinessContact),
        allows_mail: Set(AllowsMail::Unknown),
        gave_address: Set(true),
        run_id: Set(None),
        read_at: Set(TEST_NOW),
        noted_by: Set(By(Actor::LocalOwner)),
        told_at: Set(None),
        struck_at: Set(None),
        struck_why: Set(None),
    }
}

fn some_settings(txn: &TenantTxn) -> settings::ActiveModel {
    settings::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        merge_when_sure: Set(true),
        keep_untold: Set(false),
        keep_untold_why: Set(None),
        by: Set(By(Actor::LocalOwner)),
        at: Set(TEST_NOW),
    }
}

/// One row in every table.
async fn fill(cx: &ever_pinler_module_api::ModuleContext, txn: &TenantTxn) -> Result<(), DbErr> {
    let contact = id_of(cx, txn, "mia@example.com").await;
    erased_elsewhere(cx, txn, "ann@example.com").await;
    let person = person::Entity::insert(a_person(txn, contact))
        .exec_with_returning(txn.conn())
        .await?;
    source::Entity::insert(a_source(txn, person.project_id, contact))
        .exec_without_returning(txn.conn())
        .await?;
    settings::Entity::insert(some_settings(txn))
        .exec_without_returning(txn.conn())
        .await?;
    let tag = tag::Entity::insert(a_tag(txn, person.project_id, "Press"))
        .exec_with_returning(txn.conn())
        .await?;
    let tagged = tagged::ActiveModel {
        workspace_id: Set(tag.workspace_id),
        tag_id: Set(tag.id),
        subject: Set(Subject::Person),
        subject_id: Set(contact),
        project_id: Set(tag.project_id),
    };
    tagged::Entity::insert(tagged)
        .exec_without_returning(txn.conn())
        .await?;
    field::Entity::insert(a_field(txn, 1))
        .exec_without_returning(txn.conn())
        .await?;
    note::Entity::insert(a_note(txn, person.project_id, contact))
        .exec_without_returning(txn.conn())
        .await?;
    fact::Entity::insert(a_fact(txn, person.project_id, contact))
        .exec_without_returning(txn.conn())
        .await?;
    let company = company::Entity::insert(a_company(txn, person.project_id, None))
        .exec_with_returning(txn.conn())
        .await?;
    position::Entity::insert(a_position(txn, person.project_id, contact, company.id))
        .exec_without_returning(txn.conn())
        .await?;
    relation::Entity::insert(a_relation(txn, person.project_id, contact))
        .exec_without_returning(txn.conn())
        .await?;
    duplicate::Entity::insert(a_pair(txn, person.project_id, contact, SystemIds.next()))
        .exec_without_returning(txn.conn())
        .await?;
    merge::Entity::insert(a_merge(txn, person.project_id, contact, SystemIds.next()))
        .exec_without_returning(txn.conn())
        .await?;
    let compared = compare::ActiveModel {
        workspace_id: Set(person.workspace_id),
        project_id: Set(person.project_id),
        compared_at: Set(TEST_NOW),
        counted: Set(2),
    };
    compare::Entity::insert(compared)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

pub(crate) fn a_note(txn: &TenantTxn, project: Uuid, contact: Uuid) -> note::ActiveModel {
    note::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        subject: Set(Subject::Person),
        subject_id: Set(contact),
        text: Set("Asked for a plan two teams share".to_owned()),
        written_by: Set(By(Actor::LocalOwner)),
        written_at: Set(TEST_NOW),
        changed_at: Set(None),
    }
}

fn a_position(
    txn: &TenantTxn,
    project: Uuid,
    contact: Uuid,
    company: Uuid,
) -> position::ActiveModel {
    position::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        contact_id: Set(contact),
        company_id: Set(company),
        role: Set(Some("Buyer".to_owned())),
        from_day: Set(None),
        to_day: Set(Some(TEST_NOW.date())),
        written_by: Set(By(Actor::LocalOwner)),
        written_at: Set(TEST_NOW),
    }
}

/// What somebody looks after.
fn a_relation(txn: &TenantTxn, project: Uuid, contact: Uuid) -> relation::ActiveModel {
    relation::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        contact_id: Set(contact),
        kind: Set(RelationKind::LooksAfter),
        other_id: Set(None),
        name: Set(Some("The booking page".to_owned())),
        written_by: Set(By(Actor::LocalOwner)),
        written_at: Set(TEST_NOW),
    }
}

/// Two people who may be one.
fn a_pair(txn: &TenantTxn, project: Uuid, one: Uuid, other: Uuid) -> duplicate::ActiveModel {
    duplicate::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        subject: Set(Subject::Person),
        one: Set(one.min(other)),
        other: Set(one.max(other)),
        reasons: Set(Reasons(vec![Reason::Mailbox])),
        sure: Set(true),
        state: Set(PairState::Open),
        found_at: Set(TEST_NOW),
        decided_by: Set(None),
        decided_at: Set(None),
    }
}

/// Two people who were made one, a while ago.
fn a_merge(txn: &TenantTxn, project: Uuid, stays: Uuid, goes: Uuid) -> merge::ActiveModel {
    merge::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        subject: Set(Subject::Person),
        stays: Set(stays),
        goes: Set(goes),
        gave: Set(None),
        by: Set(By(Actor::LocalOwner)),
        at: Set(TEST_NOW),
        undone_by: Set(None),
        undone_at: Set(None),
    }
}

fn a_company(txn: &TenantTxn, project: Uuid, site: Option<&str>) -> company::ActiveModel {
    company::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        name: Set(Some("Birch Boats".to_owned())),
        form: Set(Some("birch boats".to_owned())),
        site: Set(site.map(str::to_owned)),
        country: Set(None),
        size_from: Set(None),
        size_to: Set(None),
        belongs_to: Set(None),
        example: Set(false),
        stands_alone: Set(false),
        search_form: Set("birch boats".to_owned()),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

/// What somebody does where they work.
pub(crate) fn a_fact(txn: &TenantTxn, project: Uuid, contact: Uuid) -> fact::ActiveModel {
    let source = api::Source {
        kind: api::SourceKind::Typed,
        place: String::new(),
        host: None,
        at: TEST_NOW,
        basis: api::Basis::None,
        allows_mail: api::AllowsMail::Unknown,
    };
    fact::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        subject: Set(Subject::Person),
        subject_id: Set(contact),
        name: Set("people.role".to_owned()),
        about: Set(None),
        kind: Set(ValueKind::Text),
        text: Set(Some("Buyer".to_owned())),
        form: Set(Some("buyer".to_owned())),
        number: Set(None),
        day: Set(None),
        flag: Set(None),
        state: Set(FactState::Current),
        source: Set(SeenAt(source)),
        set_by: Set(By(Actor::LocalOwner)),
        observed_at: Set(TEST_NOW),
        ends_at: Set(None),
        written_at: Set(TEST_NOW),
        cleared_at: Set(None),
    }
}

pub(crate) fn a_tag(txn: &TenantTxn, project: Uuid, name: &str) -> tag::ActiveModel {
    tag::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        name: Set(name.to_owned()),
        form: Set(name.to_lowercase()),
    }
}

fn a_field(txn: &TenantTxn, position: i32) -> field::ActiveModel {
    field::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        key: Set("plan".to_owned()),
        label: Set("Plan".to_owned()),
        kind: Set(ValueKind::Text),
        choices: Set(Choices::default()),
        position: Set(Some(position)),
        removed_at: Set(None),
    }
}

#[tokio::test]
async fn no_workspace_sees_the_rows_of_another() {
    let (database, cx) = running().await;
    let probe = Probe::start(&database, async |txn: &TenantTxn| fill(&cx, txn).await).await;
    let probe = probe.expect("no leak");
    // Only a move asks for somebody in every project, and there each workspace is named.
    let theirs = probe.ids_of_the_other(&SOURCES).await.expect("their ids");
    assert_eq!(theirs.len(), 1);
}

/// What makes a good row a broken one.
type Change<T> = fn(&mut T);

#[tokio::test]
async fn the_database_refuses_a_person_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let contact = id_of(&cx, &txn, "mia@example.com").await;
    let person = |change: fn(&mut person::ActiveModel)| {
        let mut row = a_person(&txn, contact);
        change(&mut row);
        row
    };
    assert_eq!(broken_rule(&txn, person(|_| {})).await, None);
    let by_login = person(|row| {
        row.address = Set(None);
        row.address_site = Set(None);
        row.host = Set(Some("code.example.com".to_owned()));
        row.login = Set(Some("mia".to_owned()));
        row.link = Set(Some("https://code.example.com/mia".to_owned()));
    });
    assert_eq!(broken_rule(&txn, by_login).await, None);

    let broken: [(Change<person::ActiveModel>, &str); 9] = [
        (
            |row| {
                row.address = Set(None);
                row.address_site = Set(None);
            },
            "people_persons_known_by",
        ),
        (|row| row.address_site = Set(None), "people_persons_address"),
        (
            |row| row.login = Set(Some("mia".to_owned())),
            "people_persons_login",
        ),
        (|row| row.name_form = Set(None), "people_persons_name"),
        (
            |row| row.country = Set(Some("Germany".to_owned())),
            "people_persons_country",
        ),
        (
            |row| row.source_count = Set(-1),
            "people_persons_source_count",
        ),
        (
            |row| row.address_state = Set(AddressState::Checked),
            "people_persons_address_state",
        ),
        (
            |row| row.merged_into = Set(row.contact_id.clone().take()),
            "people_persons_merged_into",
        ),
        (
            |row| row.contact_id = Set(SystemIds.next()),
            "people_persons_contact",
        ),
    ];
    for (change, rule) in broken {
        let found = broken_rule(&txn, person(change)).await;
        assert_eq!(found.as_deref(), Some(rule));
    }
}

#[tokio::test]
async fn the_database_refuses_a_source_or_settings_that_are_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let source = |change: fn(&mut source::ActiveModel)| {
        let mut row = a_source(&txn, SystemIds.next(), SystemIds.next());
        change(&mut row);
        row
    };
    assert_eq!(broken_rule(&txn, source(|_| {})).await, None);
    let broken: [(Change<source::ActiveModel>, &str); 4] = [
        (|row| row.host = Set(None), "people_sources_host"),
        (
            |row| row.place = Set("x".repeat(501)),
            "people_sources_place",
        ),
        (
            |row| row.subject = Set(Subject::Company),
            "people_sources_gave_address",
        ),
        (
            |row| row.struck_at = Set(Some(TEST_NOW)),
            "people_sources_struck",
        ),
    ];
    for (change, rule) in broken {
        let found = broken_rule(&txn, source(change)).await;
        assert_eq!(found.as_deref(), Some(rule));
    }

    assert_eq!(broken_rule(&txn, some_settings(&txn)).await, None);
    let mut row = some_settings(&txn);
    row.keep_untold = Set(true);
    let found = broken_rule(&txn, row.clone()).await;
    assert_eq!(found.as_deref(), Some("people_settings_keep_untold"));
    row.keep_untold_why = Set(Some("They all bought something".to_owned()));
    assert_eq!(broken_rule(&txn, row).await, None);
}

#[tokio::test]
async fn the_database_refuses_a_tag_or_a_field_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let project = SystemIds.next();
    let press = tag::Entity::insert(a_tag(&txn, project, "Press")).exec_with_returning(txn.conn());
    press.await.expect("a tag");
    let named = async |name: &str| broken_rule(&txn, a_tag(&txn, project, name)).await;
    assert_eq!(named("News").await, None);
    assert_eq!(
        named("PRESS").await.as_deref(),
        Some("people_tags_one_a_form")
    );
    let too_long = "x".repeat(ever_pinler_people_api::TAG_LENGTH + 1);
    assert_eq!(named(&too_long).await.as_deref(), Some("people_tags_name"));

    let most = i32::try_from(ever_pinler_people_api::MAX_CUSTOM).expect("a small number");
    for (position, expected) in [
        (1, None),
        (most, None),
        (0, Some("people_fields_position")),
        (most + 1, Some("people_fields_position")),
    ] {
        let found = broken_rule(&txn, a_field(&txn, position)).await;
        assert_eq!(found.as_deref(), expected, "at place {position}");
    }
}

#[tokio::test]
async fn the_database_refuses_a_note_without_words() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    for (words, expected) in [
        ("x".to_owned(), None),
        (String::new(), Some("people_notes_text")),
        ("x".repeat(5_000), None),
        ("x".repeat(5_001), Some("people_notes_text")),
    ] {
        let mut row = a_note(&txn, SystemIds.next(), SystemIds.next());
        row.text = Set(words);
        assert_eq!(broken_rule(&txn, row).await.as_deref(), expected);
    }
}

#[tokio::test]
async fn the_database_refuses_a_fact_that_is_none_and_a_second_one_that_stands() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let (project, contact) = (SystemIds.next(), SystemIds.next());
    let broken: [(Change<fact::ActiveModel>, &str); 6] = [
        (
            |row| row.cleared_at = Set(Some(TEST_NOW)),
            "people_facts_cleared",
        ),
        (|row| row.form = Set(None), "people_facts_value"),
        (|row| row.number = Set(Some(7)), "people_facts_value"),
        (
            |row| row.kind = Set(ValueKind::Number),
            "people_facts_value",
        ),
        (|row| row.kind = Set(ValueKind::Day), "people_facts_value"),
        (
            |row| row.text = Set(Some("x".repeat(501))),
            "people_facts_text",
        ),
    ];
    for (change, rule) in broken {
        let mut row = a_fact(&txn, project, contact);
        change(&mut row);
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }

    let about = |product: Option<Uuid>, state: FactState| {
        let mut row = a_fact(&txn, project, contact);
        row.about = Set(product);
        row.state = Set(state);
        row
    };
    let boat = Some(SystemIds.next());
    for product in [None, boat] {
        let first = fact::Entity::insert(about(product, FactState::Current));
        let first = first.exec_without_returning(txn.conn()).await;
        first.expect("the first one stands");
        let earlier = about(product, FactState::Earlier);
        assert_eq!(broken_rule(&txn, earlier).await, None);
    }
    let twice = broken_rule(&txn, about(None, FactState::Current)).await;
    assert_eq!(twice.as_deref(), Some("people_facts_one_each"));
    let twice = broken_rule(&txn, about(boat, FactState::Current)).await;
    assert_eq!(twice.as_deref(), Some("people_facts_one_each"));
    let other = about(Some(SystemIds.next()), FactState::Current);
    assert_eq!(broken_rule(&txn, other).await, None);
}

#[tokio::test]
async fn the_database_refuses_a_company_that_is_none_and_a_second_one() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let project = SystemIds.next();
    let broken: [(Change<company::ActiveModel>, &str); 6] = [
        (
            |row| (row.name, row.form, row.site) = (Set(None), Set(None), Set(None)),
            "people_companies_known_by",
        ),
        (|row| row.form = Set(None), "people_companies_name"),
        (
            |row| row.country = Set(Some("pt".to_owned())),
            "people_companies_country",
        ),
        (
            |row| (row.size_from, row.size_to) = (Set(Some(50)), Set(Some(11))),
            "people_companies_size",
        ),
        (|row| row.size_to = Set(Some(11)), "people_companies_size"),
        (
            |row| row.site = Set(Some("x".repeat(254))),
            "people_companies_site",
        ),
    ];
    for (change, rule) in broken {
        let mut row = a_company(&txn, project, Some("birch.example.com"));
        change(&mut row);
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
    for site in [None, Some("birch.example.com")] {
        let first = company::Entity::insert(a_company(&txn, project, site));
        let first = first.exec_without_returning(txn.conn()).await;
        first.expect("a company");
    }
    let twice = broken_rule(&txn, a_company(&txn, project, None)).await;
    assert_eq!(twice.as_deref(), Some("people_companies_one_name"));
    let twice = broken_rule(&txn, a_company(&txn, project, Some("birch.example.com"))).await;
    assert_eq!(twice.as_deref(), Some("people_companies_one_site"));
    let other_site = a_company(&txn, project, Some("birch.example.org"));
    assert_eq!(broken_rule(&txn, other_site).await, None);
    let elsewhere = a_company(&txn, SystemIds.next(), Some("birch.example.com"));
    assert_eq!(broken_rule(&txn, elsewhere).await, None);
}

#[tokio::test]
async fn the_database_refuses_a_pair_that_is_none_and_a_second_one() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let (project, ines, mia) = (SystemIds.next(), SystemIds.next(), SystemIds.next());
    let broken: [(Change<duplicate::ActiveModel>, &str); 5] = [
        (
            |row| std::mem::swap(&mut row.one, &mut row.other),
            "people_duplicates_order",
        ),
        (|row| row.other = row.one.clone(), "people_duplicates_order"),
        (
            |row| row.reasons = Set(Reasons(Vec::new())),
            "people_duplicates_reasons",
        ),
        (
            |row| row.state = Set(PairState::Different),
            "people_duplicates_decided",
        ),
        (
            |row| row.decided_at = Set(Some(TEST_NOW)),
            "people_duplicates_decided",
        ),
    ];
    for (change, rule) in broken {
        let mut row = a_pair(&txn, project, ines, mia);
        change(&mut row);
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
    let first = duplicate::Entity::insert(a_pair(&txn, project, ines, mia));
    let first = first.exec_without_returning(txn.conn()).await;
    first.expect("a pair");
    let twice = broken_rule(&txn, a_pair(&txn, project, mia, ines)).await;
    assert_eq!(twice.as_deref(), Some("people_duplicates_once"));
    let elsewhere = a_pair(&txn, SystemIds.next(), ines, mia);
    assert_eq!(broken_rule(&txn, elsewhere).await, None);
}

/// A value of the contract, as its text.
fn told(value: impl Serialize) -> Value {
    serde_json::to_value(value).expect("JSON")
}

#[tokio::test]
async fn every_value_of_the_contract_is_kept_as_its_own_text() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let contact = id_of(&cx, &txn, "mia@example.com").await;
    let source = || a_source(&txn, SystemIds.next(), contact);
    for kind in SourceKind::iter() {
        assert_eq!(told(api::SourceKind::from(kind)), json!(kind.to_value()));
        assert_eq!(SourceKind::from(api::SourceKind::from(kind)), kind);
        let mut row = source();
        row.kind = Set(kind);
        assert_eq!(broken_rule(&txn, row).await, None);
        let mut row = a_person(&txn, contact);
        row.source_kind = Set(kind);
        assert_eq!(broken_rule(&txn, row).await, None);
    }
    for basis in Basis::iter() {
        assert_eq!(told(api::Basis::from(basis)), json!(basis.to_value()));
        assert_eq!(Basis::from(api::Basis::from(basis)), basis);
        let mut row = source();
        row.basis = Set(basis);
        assert_eq!(broken_rule(&txn, row).await, None);
        let mut row = a_person(&txn, contact);
        row.basis = Set(basis);
        assert_eq!(broken_rule(&txn, row).await, None);
    }
    for allows in AllowsMail::iter() {
        assert_eq!(
            told(api::AllowsMail::from(allows)),
            json!(allows.to_value())
        );
        assert_eq!(AllowsMail::from(api::AllowsMail::from(allows)), allows);
        let mut row = source();
        row.allows_mail = Set(allows);
        assert_eq!(broken_rule(&txn, row).await, None);
    }
    for state in AddressState::iter() {
        let mut row = a_person(&txn, contact);
        row.address_state = Set(state);
        row.address_checked_at = Set((state != AddressState::NotChecked).then_some(TEST_NOW));
        assert_eq!(broken_rule(&txn, row).await, None);
    }
}

#[derive(Default)]
struct Rows(Vec<(TableName, Value)>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push((table.clone(), row));
        Ok(())
    }
}

#[tokio::test]
async fn the_data_goes_with_its_workspace_and_only_its_own() {
    let (database, cx) = running().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    for workspace in [acme, birch] {
        let txn = begin(cx.db(), workspace).await;
        fill(&cx, &txn).await.expect("a row in every table");
        txn.commit().await.expect("kept");
    }
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let export = async |workspace| {
        let mut rows = Rows::default();
        let done = PeoplePlan.export(&cx, &txn, workspace, &mut rows).await;
        done.expect("rows");
        rows.0
    };
    let rows = export(acme).await;
    let mut exported: Vec<&TableName> = rows.iter().map(|(table, _)| table).collect();
    exported.dedup();
    let every: Vec<TableName> = declared().into_iter().map(|table| table.name).collect();
    assert_eq!(exported, every.iter().collect::<Vec<_>>());
    let mut owners = rows.iter().map(|(_, row)| &row["workspace_id"]);
    assert!(owners.all(|owner| *owner == json!(acme.uuid())));
    let hidden = |row: &Value| row.get("mark").is_some() || row.get("mark_key").is_some();
    assert!(!rows.iter().any(|(_, row)| hidden(row)), "no key, no mark");

    // Both know Mia, and after the move the workspace has one of her.
    let moved = PeoplePlan.relocate(&cx, &txn, acme, birch).await;
    moved.expect("moved");
    assert_eq!(export(acme).await.len(), 0);
    let count = |rows: &[(TableName, Value)], name: &str| {
        let of_table = rows.iter().filter(|(table, _)| table.as_str() == name);
        of_table.count()
    };
    let rows = export(birch).await;
    assert_eq!(count(&rows, "people_persons"), 2);
    assert_eq!(count(&rows, "people_sources"), 2);
    assert_eq!(count(&rows, "people_settings"), 2);
    assert_eq!(count(&rows, "people_tags"), 2);
    assert_eq!(count(&rows, "people_fields"), 2);
    assert_eq!(count(&rows, "people_notes"), 2);
    assert_eq!(count(&rows, "people_facts"), 2);
    assert_eq!(count(&rows, "people_companies"), 2);
    let tagged = rows.iter().filter(|(table, _)| *table == TAGGED);
    let tagged: Vec<&Value> = tagged.map(|(_, row)| &row["subject_id"]).collect();
    assert_eq!(tagged.len(), 2);
    assert_eq!(tagged[0], tagged[1], "Mia has the tags of both");
    let kept = crate::known::declared().into_iter();
    let kept: Vec<usize> = kept
        .map(|table| count(&rows, table.name.as_str()))
        .collect();
    assert_eq!(kept, [1, 2, 3], "one key, one of her, and who was erased");
    let pairs = rows.iter().filter(|(table, _)| *table == DUPLICATES);
    let pairs: Vec<&Value> = pairs.map(|(_, row)| row).collect();
    assert_eq!(pairs.len(), 2);
    for pair in pairs {
        assert!(
            [&pair["first_id"], &pair["second_id"]].contains(&tagged[0]),
            "{pair}"
        );
    }
    let merges = rows.iter().filter(|(table, _)| *table == MERGES);
    let merges: Vec<&Value> = merges.map(|(_, row)| &row["stays"]).collect();
    assert_eq!(merges, [tagged[0], tagged[0]]);
    assert_eq!(count(&rows, "people_compares"), 2);
    assert_eq!(count(&rows, "people_nights"), 1, "the server asks once");
    assert_eq!(rows.len(), 35);
    PeoplePlan.erase(&cx, &txn, birch).await.expect("erased");
    assert_eq!(export(birch).await.len(), 0);
    txn.commit().await.expect("kept");
}

#[tokio::test]
async fn made_up_people_stay_behind() {
    let (database, cx) = running().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let txn = begin(cx.db(), acme).await;
    let mut ids = Vec::new();
    for (address, example) in [("real@example.com", false), ("made-up@example.com", true)] {
        let contact = id_of(&cx, &txn, address).await;
        let mut row = a_person(&txn, contact);
        row.address = Set(Some(address.to_owned()));
        row.first_address = Set(Some(address.to_owned()));
        row.example = Set(example);
        let row = person::Entity::insert(row).exec_with_returning(txn.conn());
        let project = row.await.expect("a person").project_id;
        let source = source::Entity::insert(a_source(&txn, project, contact));
        let source = source.exec_without_returning(txn.conn());
        source.await.expect("a source");
        let note = note::Entity::insert(a_note(&txn, project, contact));
        let note = note.exec_without_returning(txn.conn());
        note.await.expect("a note");
        let fact = fact::Entity::insert(a_fact(&txn, project, contact));
        let fact = fact.exec_without_returning(txn.conn());
        fact.await.expect("a fact");
        ids.push((project, contact));
    }
    let [(project, real), (_, made_up)] = ids[..] else {
        panic!("two people");
    };
    let mut introduced = a_relation(&txn, project, real);
    introduced.kind = Set(RelationKind::IntroducedBy);
    introduced.name = Set(None);
    introduced.other_id = Set(Some(made_up));
    for row in [a_relation(&txn, project, real), introduced] {
        let row = relation::Entity::insert(row).exec_without_returning(txn.conn());
        row.await.expect("a relation");
    }
    let pair = duplicate::Entity::insert(a_pair(&txn, project, real, made_up));
    let pair = pair.exec_without_returning(txn.conn());
    pair.await.expect("a pair");
    let merge = merge::Entity::insert(a_merge(&txn, project, real, made_up));
    let merge = merge.exec_without_returning(txn.conn());
    merge.await.expect("a merge");
    txn.commit().await.expect("kept");
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let moved = PeoplePlan.relocate(&cx, &txn, acme, birch).await;
    moved.expect("moved");
    let people = person::Entity::find().all(txn.conn()).await;
    let people = people.expect("an answer");
    assert_eq!(people.len(), 1);
    assert_eq!(people[0].address.as_deref(), Some("real@example.com"));
    assert_eq!(people[0].workspace_id, birch.uuid());
    let sources = source::Entity::find().all(txn.conn()).await;
    let sources = sources.expect("an answer");
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].subject_id, people[0].contact_id);
    let relations = relation::Entity::find().all(txn.conn()).await;
    let relations = relations.expect("an answer");
    assert_eq!(relations.len(), 1, "nobody made up introduced them");
    assert_eq!(relations[0].kind, RelationKind::LooksAfter);
    let pairs = duplicate::Entity::find().all(txn.conn()).await;
    assert_eq!(pairs.expect("an answer").len(), 0);
    let merges = merge::Entity::find().all(txn.conn()).await;
    assert_eq!(merges.expect("an answer").len(), 0);
    let notes = note::Entity::find().all(txn.conn()).await;
    let notes = notes.expect("an answer");
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].subject_id, people[0].contact_id);
    let facts = fact::Entity::find().all(txn.conn()).await;
    let facts = facts.expect("an answer");
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].subject_id, people[0].contact_id);
}

#[tokio::test]
async fn the_database_refuses_a_position_or_a_relation_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let (project, contact) = (SystemIds.next(), SystemIds.next());
    let company = a_company(&txn, project, None);
    let company = company::Entity::insert(company).exec_with_returning(txn.conn());
    let company = company.await.expect("a company").id;
    let broken: [(Change<position::ActiveModel>, &str); 3] = [
        (
            |row| row.role = Set(Some(String::new())),
            "people_positions_role",
        ),
        (
            |row| row.from_day = Set(TEST_NOW.date().next_day()),
            "people_positions_days",
        ),
        (
            |row| row.company_id = Set(SystemIds.next()),
            "people_positions_company",
        ),
    ];
    for (change, rule) in broken {
        let mut row = a_position(&txn, project, contact, company);
        change(&mut row);
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
    let broken: [(Change<relation::ActiveModel>, &str); 4] = [
        (|row| row.name = Set(None), "people_relations_other"),
        (
            |row| {
                row.name = Set(None);
                row.other_id = Set(Some(SystemIds.next()));
            },
            "people_relations_other",
        ),
        (
            |row| {
                row.kind = Set(RelationKind::IntroducedBy);
                row.other_id = Set(Some(SystemIds.next()));
            },
            "people_relations_other",
        ),
        (
            |row| row.name = Set(Some("x".repeat(201))),
            "people_relations_name",
        ),
    ];
    for (change, rule) in broken {
        let mut row = a_relation(&txn, project, contact);
        change(&mut row);
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
}
