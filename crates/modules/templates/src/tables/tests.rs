// SPDX-License-Identifier: Apache-2.0
//! What the tables hold and refuse, and that no workspace sees the texts of another.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule, changes_let_through};
use ever_pinler_db::{DbErr, MigrationSet, Migrator, TableDecl, TenantTxn, workspaces};
use ever_pinler_module_api::Module as _;
use ever_pinler_templates_api::TemplateKind;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::entity::prelude::*;
use sea_orm::{Iterable as _, SqlErr};
use sea_orm_migration::MigrationTrait;
use serde_json::json;

use super::kinds::{StoredKind, StoredPurpose};
use super::link::LinkState;
use super::{approval, declared, item, link, link_count, text, version, version_picture};
use crate::texts::StoredWords;
use crate::versions::room::size_of;
use crate::{TemplatesModule, migrations};

pub(crate) async fn database() -> TestDatabase {
    TestDatabase::migrated(TemplatesModule.migrations()).await
}

pub(crate) async fn first_workspace(database: &TestDatabase) -> TenantTxn {
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    txn.expect("a transaction")
}

pub(crate) fn somebody() -> Json {
    serde_json::to_value(Actor::LocalOwner).expect("JSON")
}

/// A template with a name in English.
pub(crate) fn an_item(txn: &TenantTxn, name: &str) -> item::ActiveModel {
    item::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(Uuid::from_u128(7)),
        kind: Set(StoredKind::EMail),
        name: Set(name.to_owned()),
        name_key: Set(name.to_lowercase()),
        description: Set(String::new()),
        goal: Set(None),
        language: Set("en".to_owned()),
        owner_kind: Set(None),
        owner_id: Set(None),
        origin: Set(None),
        revision: Set(1),
        archived_at: Set(None),
        created_by: Set(somebody()),
        created_at: Set(TEST_NOW),
        changed_by: Set(somebody()),
        changed_at: Set(TEST_NOW),
    }
}

/// The confirmation of an audience, which has its name in the module of audiences.
pub(crate) fn of_an_audience(txn: &TenantTxn, audience: Uuid) -> item::ActiveModel {
    item::ActiveModel {
        kind: Set(StoredKind::Confirmation),
        owner_kind: Set(Some("subscribers:audience".to_owned())),
        owner_id: Set(Some(audience)),
        ..an_item(txn, "")
    }
}

pub(crate) fn a_draft(txn: &TenantTxn, item: Uuid) -> text::ActiveModel {
    text::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        item_id: Set(item),
        language: Set("en".to_owned()),
        subject: Set(json!([])),
        preview: Set(json!([])),
        blocks: Set(json!([])),
        revision: Set(1),
        approved_version_id: Set(None),
        asked_version_id: Set(None),
        made_from_version_id: Set(None),
        suggested_by: Set(None),
        size: Set(500),
        changed_by: Set(somebody()),
        changed_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_version(txn: &TenantTxn, item: Uuid, number: i32) -> version::ActiveModel {
    version::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        item_id: Set(item),
        language: Set("en".to_owned()),
        number: Set(number),
        purpose: Set(StoredPurpose::Marketing),
        subject: Set(json!([])),
        preview: Set(json!([])),
        blocks: Set(json!([])),
        brand_id: Set(None),
        brand_own: Set(json!({})),
        fields: Set(vec!["contact.first_name".to_owned()]),
        mark: Set("a".repeat(64)),
        findings: Set(None),
        rules_dated: Set(None),
        size: Set(500),
        key: Set(None),
        created_by: Set(somebody()),
        created_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_yes(txn: &TenantTxn, version: Uuid) -> approval::ActiveModel {
    approval::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        version_id: Set(version),
        covers: Set(json!({})),
        fingerprint: Set("b".repeat(64)),
        by: Set(somebody()),
        at: Set(TEST_NOW),
        source: Set(None),
        withdraws: Set(None),
    }
}

/// A template with its draft, a version with a picture, and a yes to it: a row in every table.
pub(crate) async fn add_rows(txn: &TenantTxn) -> Result<(), DbErr> {
    let item = item::ActiveModel {
        project_id: Set(SystemIds.next()),
        ..an_item(txn, "Spring")
    };
    let id = *item.id.as_ref();
    let version = a_version(txn, id, 1);
    let version_id = *version.id.as_ref();
    let picture = version_picture::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        version_id: Set(version_id),
        picture_id: Set(SystemIds.next()),
    };
    let conn = txn.conn();
    item.insert(conn).await?;
    a_draft(txn, id).insert(conn).await?;
    version.insert(conn).await?;
    picture.insert(conn).await?;
    a_yes(txn, version_id).insert(conn).await?;
    let link = link::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        address_key: Set("0f".repeat(32)),
        address: Set("https://slotwise.test/".to_owned()),
        asked_at: Set(TEST_NOW),
        try_id: Set(SystemIds.next()),
        later_at: Set(None),
        state: Set(Some(LinkState::Works)),
        status: Set(Some(200)),
        why_not: Set(None),
        led_to: Set(None),
        tried_at: Set(Some(TEST_NOW)),
    };
    link.insert(conn).await?;
    let count = link_count::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        host: Set("slotwise.test".to_owned()),
        since: Set(TEST_NOW),
        tries: Set(1),
    };
    count.insert(conn).await?;
    Ok(())
}

#[tokio::test]
async fn no_workspace_sees_the_texts_of_another() {
    let database = database().await;
    Probe::start(&database, add_rows).await.expect("no leak");
}

#[tokio::test]
async fn nothing_in_a_version_or_a_yes_can_be_changed_by_the_server() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    add_rows(&txn).await.expect("a row in every table");
    let frozen: Vec<TableDecl> = declared()
        .into_iter()
        .filter(TableDecl::is_frozen)
        .collect();
    let names: Vec<&str> = frozen.iter().map(|table| table.name.as_str()).collect();
    assert_eq!(names, ["templates_version_pictures", "templates_approvals"]);
    for table in &frozen {
        let let_through = changes_let_through(&txn, table).await;
        assert_eq!(let_through, Vec::<String>::new());
    }
    // A version can go, and nothing in it can change.
    let versions = declared().swap_remove(2);
    let let_through = changes_let_through(&txn, &versions).await;
    assert_eq!(let_through, ["taking rows out"]);
    // The same question about a table that may change finds every column, so it does not answer "none" by itself.
    let drafts = declared().swap_remove(1);
    let let_through = changes_let_through(&txn, &drafts).await;
    assert_eq!(let_through.len(), text::Column::iter().count() + 1);
}

#[tokio::test]
async fn a_version_somebody_approved_stays_and_another_one_takes_its_pictures_along() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    add_rows(&txn).await.expect("a row in every table");
    let shown = version_picture::Entity::find();
    let shown = shown.one(txn.conn()).await.expect("an answer");
    let approved = shown.expect("a picture").version_id;
    let other = a_version(&txn, SystemIds.next(), 1);
    let other_id = *other.id.as_ref();
    other.insert(txn.conn()).await.expect("a version");
    let picture = version_picture::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        version_id: Set(other_id),
        picture_id: Set(SystemIds.next()),
    };
    picture.insert(txn.conn()).await.expect("a picture");

    let take_out = |id| version::Entity::delete_by_id((txn.scope().workspace().uuid(), id));
    let gone = take_out(other_id).exec(txn.conn()).await.expect("it goes");
    assert_eq!(gone.rows_affected, 1);
    let left = version_picture::Entity::find().all(txn.conn()).await;
    let left: Vec<Uuid> = left
        .expect("rows")
        .iter()
        .map(|row| row.version_id)
        .collect();
    assert_eq!(left, [approved]);
    let refused = take_out(approved).exec(txn.conn()).await;
    let refused = refused.expect_err("a yes holds it");
    let held = matches!(
        refused.sql_err(),
        Some(SqlErr::ForeignKeyConstraintViolation(_))
    );
    assert!(held, "{refused}");
}

/// The migrations of a server that ran before the module knew how much a text takes.
fn before_sizes() -> Vec<Box<dyn MigrationTrait>> {
    let mut migrations = migrations::all();
    migrations.truncate(2);
    migrations
}

#[tokio::test]
async fn texts_that_were_there_before_know_what_they_take() {
    let old = MigrationSet::of_module(&crate::ID, before_sizes, declared());
    let old = Migrator::new([old]);
    let database = TestDatabase::empty(old.clone()).await;
    let (settings, clock) = (database.settings(), FixedClock::at(TEST_NOW));
    old.up(&settings, &clock).await.expect("the old tables");
    let owner = database.owner().await.txn().await;
    let owner = owner.expect("a transaction");
    for workspace in two_workspaces() {
        let added = workspaces::add(&owner, &workspace, TEST_NOW).await;
        added.expect("a workspace");
    }
    owner.commit().await.expect("two workspaces");

    let txn = first_workspace(&database).await;
    let id = SystemIds.next();
    let words = json!([{ "words": "Größe" }]);
    let draft = text::ActiveModel {
        blocks: Set(words.clone()),
        size: NotSet,
        ..a_draft(&txn, id)
    };
    let version = version::ActiveModel {
        blocks: Set(words.clone()),
        findings: Set(Some(words.clone())),
        rules_dated: Set(Some(TEST_NOW.date())),
        size: NotSet,
        ..a_version(&txn, id, 1)
    };
    let (draft, version) = (
        text::Entity::insert(draft),
        version::Entity::insert(version),
    );
    let conn = txn.conn();
    draft.exec_without_returning(conn).await.expect("a draft");
    let added = version.exec_without_returning(conn).await;
    added.expect("a version");
    txn.commit().await.expect("kept");

    let new = Migrator::new(TemplatesModule.migrations());
    let applied = new.up(&settings, &clock).await.expect("the new tables");
    let applied: Vec<_> = applied.iter().map(|one| one.migration.as_str()).collect();
    assert_eq!(applied, ["m0003_room"]);
    let txn = first_workspace(&database).await;
    let draft = text::Entity::find().one(txn.conn()).await;
    let draft = draft.expect("an answer").expect("a draft");
    let version = version::Entity::find().one(txn.conn()).await;
    let version = version.expect("an answer").expect("a version");
    // The database writes a space after a colon, and the module does not.
    let nothing = json!([]);
    let of_draft = StoredWords::of_draft(&draft).size() + 1;
    let of_version = size_of(&[&nothing, &nothing, &words, &words]) + 2;
    assert_eq!((draft.size, version.size), (of_draft, of_version));
}

#[tokio::test]
async fn two_texts_in_use_never_share_a_name() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    an_item(&txn, "Spring")
        .insert(txn.conn())
        .await
        .expect("the first");
    let taken = broken_rule(&txn, an_item(&txn, "SPRING")).await;
    assert_eq!(taken.as_deref(), Some("templates_items_one_name"));
    let archived = item::ActiveModel {
        archived_at: Set(Some(TEST_NOW)),
        ..an_item(&txn, "Spring")
    };
    assert_eq!(broken_rule(&txn, archived).await, None);
    let in_another_project = item::ActiveModel {
        project_id: Set(Uuid::from_u128(8)),
        ..an_item(&txn, "Spring")
    };
    assert_eq!(broken_rule(&txn, in_another_project).await, None);
}

#[tokio::test]
async fn a_record_has_one_text_of_each_kind() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let audience = SystemIds.next();
    of_an_audience(&txn, audience)
        .insert(txn.conn())
        .await
        .expect("the first");
    let second = broken_rule(&txn, of_an_audience(&txn, audience)).await;
    assert_eq!(second.as_deref(), Some("templates_items_one_of_owner"));
    let welcome = item::ActiveModel {
        kind: Set(StoredKind::Welcome),
        ..of_an_audience(&txn, audience)
    };
    assert_eq!(broken_rule(&txn, welcome).await, None);
    let of_another = of_an_audience(&txn, SystemIds.next());
    assert_eq!(broken_rule(&txn, of_another).await, None);
}

#[tokio::test]
async fn a_row_that_makes_no_sense_is_refused() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let half = item::ActiveModel {
        owner_kind: Set(None),
        ..of_an_audience(&txn, SystemIds.next())
    };
    let items = [
        (an_item(&txn, ""), "templates_items_name"),
        (an_item(&txn, &"a".repeat(121)), "templates_items_name"),
        (half, "templates_items_owner"),
    ];
    for (row, rule) in items {
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
    let item = SystemIds.next();
    let first = version::ActiveModel {
        key: Set(Some("seed-1".to_owned())),
        ..a_version(&txn, item, 1)
    };
    first.clone().insert(txn.conn()).await.expect("the first");
    let same_save = version::ActiveModel {
        id: Set(SystemIds.next()),
        number: Set(2),
        ..first
    };
    let no_mark = version::ActiveModel {
        mark: Set("A".repeat(64)),
        ..a_version(&txn, item, 2)
    };
    let versions = [
        (a_version(&txn, item, 1), "templates_versions_one_number"),
        (a_version(&txn, item, 0), "templates_versions_number"),
        (same_save, "templates_versions_one_save"),
        (no_mark, "templates_versions_mark"),
    ];
    for (row, rule) in versions {
        assert_eq!(broken_rule(&txn, row).await.as_deref(), Some(rule));
    }
}

#[test]
fn a_kind_is_stored_as_the_contract_writes_it() {
    for stored in StoredKind::iter() {
        let kind = TemplateKind::from(stored);
        assert_eq!(json!(kind), json!(stored.to_value()));
        assert_eq!(StoredKind::from(kind), stored);
        let purpose = StoredPurpose::from(kind.purpose());
        assert_eq!(json!(kind.purpose()), json!(purpose.to_value()));
    }
}
