// SPDX-License-Identifier: Apache-2.0
//! What an owner of a workspace saves, in the tables of the host.

use std::collections::BTreeMap;
use std::time::Duration;

use ever_pinler_core::contract::Nothing;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::Db;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::ApiError;
use ever_pinler_module_api::{AccountView, Lock, PartRefusal, PartView, Unavailable};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema, Field};
use ever_pinler_plugin_api::{Capability, EnvVar};
use ever_pinler_plugin_host::{Registry, migration_set};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::{Map, Value, json};

use crate::support::*;

/// A supplier with an address that is shown and a key that is not.
fn supplier() -> TestPlugin {
    let key = EnvVar::optional("PINLER_SEARCH_KEY", "The key.").secret();
    let site = EnvVar::optional("PINLER_SEARCH_SITE", "The address.");
    let account = vec![
        CredentialField::secret("key", "Key").or_variable("PINLER_SEARCH_KEY"),
        CredentialField::plain("site", "Address").or_variable("PINLER_SEARCH_SITE"),
    ];
    let manifest = plugin("example.supplier")
        .env(key)
        .env(site)
        .credentials(CredentialsSchema::new(account))
        .capability(Capability::Secrets(vec!["key".into()]));
    search(manifest)
}

fn registry() -> Registry {
    let limit = Field::whole_number("limit", "Limit", 1, 10).default(3);
    let mut notes = notes_module();
    notes.manifest = notes.manifest.settings(vec![limit]);
    let mut reports = module("reports");
    reports.manifest = Manifest {
        title: "Reports".to_owned(),
        ..reports.manifest.requires::<dyn Notes>()
    };
    let mut platform = module("platform");
    platform.manifest = platform.manifest.always_on();
    Registry::default()
        .module(notes)
        .module(reports)
        .module(platform)
        .plugin(supplier())
        .plugin(mail(plugin("example.mail")))
}

async fn database() -> (TestDatabase, Db, [TenantScope; 2]) {
    let database = TestDatabase::migrated([migration_set()]).await;
    let db = database.app().await;
    let scopes = two_workspaces().map(|one| TenantScope::for_workspace(one.id));
    (database, db, scopes)
}

async fn view(running: &Running, scope: &TenantScope, part: &str) -> PartView {
    let parts = running.context("platform").parts();
    let views = parts.list(scope).await.expect("a list");
    let mut views = views.into_iter();
    let view = views.find(|one| one.manifest.id.as_str() == part);
    view.expect("the part is in the list")
}

fn fields(values: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<Secret>> {
    let values = values.iter();
    values
        .map(|(name, value)| ((*name).to_owned(), value.map(Secret::new)))
        .collect()
}

#[tokio::test]
async fn a_switch_holds_once_the_transaction_of_the_module_is_kept() {
    let (_database, db, [acme, birch]) = database().await;
    let running = start_on(&registry(), &[], db.clone()).expect("a host");
    let parts = running.context("platform").parts();
    let reports = part_id("reports");
    for (keep, stays_on) in [(false, true), (true, false)] {
        let txn = db.tenant_txn(&acme).await.expect("a transaction");
        parts.switch(&txn, &reports, false).await.expect("a switch");
        let ended = if keep {
            txn.commit().await
        } else {
            txn.rollback().await
        };
        ended.expect("the end");
        assert_eq!(running.host.is_on(&acme, &reports).await, Ok(stays_on));
        assert_eq!(view(&running, &acme, "reports").await.on, stays_on);
    }
    assert_eq!(running.host.is_on(&birch, &reports).await, Ok(true));
}

#[tokio::test]
async fn a_part_that_must_stay_on_says_why() {
    let (_database, db, [acme, _]) = database().await;
    let running = start_on(&registry(), &[], db.clone()).expect("a host");
    let parts = running.context("platform").parts();
    let needed = Lock::NeededBy(vec!["Reports".to_owned()]);
    let txn = db.tenant_txn(&acme).await.expect("a transaction");
    for (part, lock, sentence) in [
        ("platform", Lock::AlwaysOn, "A module is always on."),
        (
            "notes",
            needed,
            "A module stays on, because Reports needs it.",
        ),
        (
            "example.mail",
            Lock::ChosenByOperator,
            "A plugin was chosen by the operator for everybody here.",
        ),
    ] {
        assert_eq!(view(&running, &acme, part).await.lock, Some(lock));
        let part = part_id(part);
        let refusal = parts.switch(&txn, &part, false).await.expect_err("a lock");
        let error = ApiError::from(refusal);
        assert_eq!(error.problem.status, 409);
        assert_eq!(error.problem.message, sentence);
        parts.switch(&txn, &part, true).await.expect("it is on");
    }
    let unknown = parts.switch(&txn, &part_id("unknown"), false).await;
    assert!(matches!(unknown, Err(PartRefusal::Unknown)));
    assert_eq!(view(&running, &acme, "reports").await.lock, None);
}

#[tokio::test]
async fn an_account_nothing_would_use_is_refused() {
    let (_database, db, [acme, _]) = database().await;
    let key = EnvVar::optional("PINLER_MAIL_KEY", "The key.").secret();
    let field = CredentialField::secret("key", "Key").or_variable("PINLER_MAIL_KEY");
    let with_key = plugin("example.mail")
        .env(key)
        .credentials(CredentialsSchema::new(vec![field]))
        .capability(Capability::Secrets(vec!["key".into()]));
    let mut platform = module("platform");
    platform.manifest = platform.manifest.always_on();
    let registry = Registry::default()
        .module(platform)
        .plugin(supplier())
        .plugin(mail(with_key));
    let running = start_on(&registry, &[], db.clone()).expect("a host");
    let parts = running.context("platform").parts();
    let txn = db.tenant_txn(&acme).await.expect("a transaction");
    let own = || fields(&[("key", Some("own-key"))]);
    let shared = part_id("example.mail");
    let refusal = parts.save_account(&txn, &shared, own()).await;
    let error = ApiError::from(refusal.expect_err("nothing would use it"));
    assert_eq!(error.problem.status, 409);
    assert_eq!(
        error.problem.message,
        "A plugin takes no account here: the operator sets it up for everybody."
    );
    let connection = part_id("example.supplier");
    let saved = parts.save_account(&txn, &connection, own()).await;
    saved.expect("a connection takes one");
    for (part, takes_account) in [
        ("example.mail", false),
        ("example.supplier", true),
        ("platform", false),
    ] {
        let view = view(&running, &acme, part).await;
        assert_eq!(view.takes_account, takes_account, "{part}");
    }
}

#[tokio::test]
async fn settings_are_checked_before_they_are_saved() {
    let (_database, db, [acme, _]) = database().await;
    let running = start_on(&registry(), &[], db.clone()).expect("a host");
    let cx = running.context("notes");
    let notes = part_id("notes");
    let limit = |limit: i32| Map::from_iter([("limit".to_owned(), json!(limit))]);
    let txn = db.tenant_txn(&acme).await.expect("a transaction");
    let refusal = cx.parts().set(&txn, &notes, limit(11)).await;
    let Err(PartRefusal::Invalid(problems)) = refusal else {
        panic!("it must refuse: {refusal:?}");
    };
    assert_eq!(problems[0].path, "limit");
    let saved = cx.parts().set(&txn, &notes, limit(7)).await;
    saved.expect("the settings");
    txn.commit().await.expect("the end");
    let settings: Value = cx.settings(&acme).await.expect("the settings");
    assert_eq!(settings, json!({ "limit": 7 }));
    let shown = view(&running, &acme, "notes").await.settings;
    assert_eq!(shown["limit"], json!(7));
}

#[tokio::test]
async fn an_account_is_saved_field_by_field_and_never_shown() {
    let (_database, db, [acme, birch]) = database().await;
    let operators = [
        ("PINLER_SEARCH_KEY", "operators-key"),
        ("PINLER_SEARCH_SITE", "https://example.com"),
    ];
    let running = start_on(&registry(), &operators, db.clone()).expect("a host");
    let supplier = part_id("example.supplier");
    let cx = running.context("platform");
    let save = async |values: &[(&str, Option<&str>)]| {
        let txn = db.tenant_txn(&acme).await.expect("a transaction");
        let saved = cx.parts().save_account(&txn, &supplier, fields(values));
        saved.await?;
        txn.commit().await.expect("the end");
        Ok::<(), PartRefusal>(())
    };
    let says = async |scope: &TenantScope| {
        let search = cx.connected::<dyn Search>(scope, &supplier).await?;
        let said = search.say(&call(), Nothing {}).await.expect("a word");
        Ok::<String, Unavailable>(said.text)
    };

    let before = view(&running, &acme, "example.supplier").await;
    assert_eq!(before.account, None);
    assert!(before.uses_operators_account && before.configured);
    let with_operators = "example.supplier with operators-key";
    assert_eq!(says(&acme).await.as_deref(), Ok(with_operators));

    save(&[("key", Some("own-key"))]).await.expect("half of it");
    let half = view(&running, &acme, "example.supplier").await;
    assert!(!half.uses_operators_account && !half.configured);
    assert_eq!(says(&acme).await, Err(Unavailable::NotConnected));

    let site = "https://acme.example.com";
    save(&[("site", Some(site))]).await.expect("the other half");
    let full = view(&running, &acme, "example.supplier").await;
    let account = AccountView {
        filled: vec!["key".to_owned(), "site".to_owned()],
        shown: BTreeMap::from([("site".to_owned(), site.to_owned())]),
        saved_at: TEST_NOW,
    };
    assert_eq!(full.account, Some(account));
    assert!(full.configured);
    let with_own = "example.supplier with own-key";
    assert_eq!(says(&acme).await.as_deref(), Ok(with_own));
    assert_eq!(says(&birch).await.as_deref(), Ok(with_operators));

    let refused = save(&[
        ("key", Some(" ")),
        ("other", Some("x")),
        ("site", Some("a\nb")),
    ]);
    let Err(PartRefusal::Invalid(problems)) = refused.await else {
        panic!("it must refuse");
    };
    let paths: Vec<_> = problems.iter().map(|one| one.path.as_str()).collect();
    assert_eq!(paths, ["key", "other", "site"]);

    save(&[("key", None), ("site", None)]).await.expect("empty");
    let empty = view(&running, &acme, "example.supplier").await;
    assert_eq!(empty.account, None);
    assert!(empty.uses_operators_account);
}

#[tokio::test]
async fn a_plugin_says_what_it_needs_beside_a_whole_account() {
    let (_database, db, [acme, birch]) = database().await;
    let mut supplier = supplier();
    let lacking = EnvVar::optional("PINLER_TEST_LACKING", "What it lacks.");
    supplier.manifest = supplier.manifest.env(lacking);
    let mut platform = module("platform");
    platform.manifest = platform.manifest.always_on();
    let registry = Registry::default().module(platform).plugin(supplier);
    let id = part_id("example.supplier");
    let account = [
        ("key", Some("made-up-key")),
        ("site", Some("https://example.com")),
    ];
    let missing = "Name a model that searches.";
    let longest = "a".repeat(300);
    let too_long = "a".repeat(301);
    for (why, said) in [
        (missing, Some(missing)),
        (longest.as_str(), Some(longest.as_str())),
        (too_long.as_str(), None),
        ("Name a model.\nSave it.", None),
        ("made-up-key is refused.", None),
    ] {
        let running = start_on(&registry, &[("PINLER_TEST_LACKING", why)], db.clone());
        let running = running.expect("a host");
        let txn = db.tenant_txn(&acme).await.expect("a transaction");
        let parts = running.context("platform").parts();
        let saved = parts.save_account(&txn, &id, fields(&account)).await;
        saved.expect("it is saved");
        txn.commit().await.expect("the end");
        let whole = view(&running, &acme, "example.supplier").await;
        assert!(!whole.configured);
        assert_eq!(whole.lacks.as_deref(), said);
        let empty = view(&running, &birch, "example.supplier").await;
        assert_eq!((empty.configured, empty.lacks), (false, None));
    }
}

#[tokio::test]
async fn a_part_of_the_account_is_enough_for_what_needs_no_more() {
    let (_database, db, [acme, _]) = database().await;
    let account = vec![
        CredentialField::secret("key", "Key"),
        CredentialField::plain("site", "Address"),
    ];
    let manifest = plugin("example.supplier")
        .credentials(CredentialsSchema::new(account))
        .capability(Capability::Secrets(vec!["key".into()]));
    let mut platform = module("platform");
    platform.manifest = platform.manifest.always_on();
    let registry = Registry::default()
        .module(platform)
        .plugin(search_and_sites(manifest));
    let running = start_on(&registry, &[], db.clone()).expect("a host");
    let supplier = part_id("example.supplier");
    let cx = running.context("platform");
    let save = async |name: &str, value: &str| {
        let txn = db.tenant_txn(&acme).await.expect("a transaction");
        let given = fields(&[(name, Some(value))]);
        let saved = cx.parts().save_account(&txn, &supplier, given).await;
        saved.expect("it is saved");
        txn.commit().await.expect("the end");
    };
    let works = async || {
        let searches = cx.connected::<dyn Search>(&acme, &supplier).await.is_ok();
        let lists = cx.connected::<dyn Sites>(&acme, &supplier).await.is_ok();
        let view = view(&running, &acme, "example.supplier").await;
        (searches, lists, view.configured)
    };

    assert_eq!(works().await, (false, false, false));
    save("key", "own-key").await;
    assert_eq!(works().await, (false, true, false), "it is not whole");
    let states = cx.plugins::<dyn Sites>(&acme).await.expect("the states");
    assert!(states.iter().all(|state| state.configured));
    save("site", "https://acme.example.com").await;
    assert_eq!(works().await, (true, true, true));
}

#[tokio::test]
async fn two_people_who_save_at_once_keep_both_fields() {
    let (_database, db, [acme, _]) = database().await;
    let running = start_on(&registry(), &[], db.clone()).expect("a host");
    let supplier = part_id("example.supplier");
    let parts = running.context("platform").parts();
    let first = db.tenant_txn(&acme).await.expect("a transaction");
    let key = fields(&[("key", Some("own-key"))]);
    let saved = parts.save_account(&first, &supplier, key).await;
    saved.expect("it is saved");

    let save_the_second = async {
        let second = db.tenant_txn(&acme).await.expect("a transaction");
        let site = fields(&[("site", Some("https://acme.example.com"))]);
        let saved = parts.save_account(&second, &supplier, site).await;
        saved.expect("it is saved");
        second.commit().await.expect("the end");
    };
    let keep_the_first = async {
        // Long enough for the second one to have read what is there, if it did not wait.
        tokio::time::sleep(Duration::from_millis(300)).await;
        first.commit().await.expect("the end");
    };
    tokio::join!(save_the_second, keep_the_first);
    let saved = view(&running, &acme, "example.supplier").await.account;
    assert_eq!(saved.expect("an account").filled, ["key", "site"]);

    let txn = db.tenant_txn(&acme).await.expect("a transaction");
    let removed = parts.remove_account(&txn, &supplier).await;
    removed.expect("it is gone");
    txn.commit().await.expect("the end");
    let after = view(&running, &acme, "example.supplier").await;
    assert_eq!(after.account, None);
}

#[tokio::test]
async fn an_account_is_tried_without_being_saved() {
    let (_database, db, [acme, birch]) = database().await;
    let operators = [
        ("PINLER_SEARCH_KEY", "operators-key"),
        ("PINLER_SEARCH_SITE", "https://example.com"),
    ];
    let running = start_on(&registry(), &operators, db.clone()).expect("a host");
    let supplier = part_id("example.supplier");
    let cx = running.context("platform");
    let tried = async |scope: &TenantScope, values: &[(&str, Option<&str>)]| {
        let given = fields(values);
        let search = cx
            .connected_with::<dyn Search>(scope, &supplier, given)
            .await?;
        let said = search.say(&call(), Nothing {}).await.expect("a word");
        Ok::<String, Unavailable>(said.text)
    };
    let says = async |scope: &TenantScope| {
        let search = cx.connected::<dyn Search>(scope, &supplier).await?;
        let said = search.say(&call(), Nothing {}).await.expect("a word");
        Ok::<String, Unavailable>(said.text)
    };

    let site = "https://acme.example.com";
    let whole = [("key", Some("tried-key")), ("site", Some(site))];
    let with_tried = "example.supplier with tried-key";
    assert_eq!(tried(&acme, &whole).await.as_deref(), Ok(with_tried));
    let untouched = view(&running, &acme, "example.supplier").await;
    assert_eq!(untouched.account, None, "nothing was saved");
    assert!(untouched.uses_operators_account);
    let with_operators = "example.supplier with operators-key";
    assert_eq!(says(&acme).await.as_deref(), Ok(with_operators));
    let half = tried(&acme, &[("key", Some("tried-key"))]).await;
    assert_eq!(
        half,
        Err(Unavailable::NotConnected),
        "half an account, as when saved"
    );

    let txn = db.tenant_txn(&acme).await.expect("a transaction");
    let own = fields(&[("key", Some("own-key")), ("site", Some(site))]);
    cx.parts()
        .save_account(&txn, &supplier, own)
        .await
        .expect("saved");
    txn.commit().await.expect("the end");
    let other = tried(&acme, &[("key", Some("other-key"))]).await;
    assert_eq!(
        other.as_deref(),
        Ok("example.supplier with other-key"),
        "the site stays"
    );
    assert_eq!(
        says(&acme).await.as_deref(),
        Ok("example.supplier with own-key")
    );
    assert_eq!(says(&birch).await.as_deref(), Ok(with_operators));

    let refused = tried(
        &acme,
        &[("key", Some(" ")), ("other", Some("hidden-value"))],
    )
    .await;
    let Err(Unavailable::Failed(log)) = refused else {
        panic!("it must refuse the fields");
    };
    assert!(log.contains("key") && log.contains("other"), "{log}");
    assert!(!log.contains("hidden-value"), "{log}");
    let nowhere = part_id("example.nowhere");
    let unknown = cx.connected_with::<dyn Search>(&acme, &nowhere, fields(&whole));
    assert!(matches!(unknown.await, Err(Unavailable::NotInstalled)));
    let kept = view(&running, &acme, "example.supplier").await.account;
    let kept = kept.expect("the saved account stays");
    assert_eq!(kept.filled, ["key", "site"], "tried fields are never saved");
    assert_eq!(kept.shown.get("site").map(String::as_str), Some(site));
}

#[tokio::test]
async fn a_workspace_keeps_more_accounts_of_a_plugin_and_each_call_uses_the_one_it_names() {
    let (_database, db, [acme, birch]) = database().await;
    let running = start_on(&registry(), &[], db.clone()).expect("a host");
    let supplier = part_id("example.supplier");
    let cx = running.context("platform");
    let says = async |scope: &TenantScope, account: Option<uuid::Uuid>| {
        let search = cx
            .connected_as::<dyn Search>(scope, &supplier, account)
            .await?;
        let said = search.say(&call(), Nothing {}).await.expect("a word");
        Ok::<String, Unavailable>(said.text)
    };
    let shop = uuid::Uuid::from_u128(1);
    let blog = uuid::Uuid::from_u128(2);
    let site = "https://acme.example.com";

    let txn = db.tenant_txn(&acme).await.expect("a transaction");
    let parts = cx.parts();
    let first = fields(&[("key", Some("first-key")), ("site", Some(site))]);
    parts
        .save_account(&txn, &supplier, first)
        .await
        .expect("saved");
    for (id, label, key) in [(shop, "Shop", "shop-key"), (blog, " Blog ", "blog-key")] {
        let more = fields(&[("key", Some(key)), ("site", Some(site))]);
        let saved = parts.save_more_account(&txn, &supplier, id, label, more);
        saved.await.expect("saved beside the first");
    }
    let unnamed = fields(&[("key", Some("unnamed-key"))]);
    let refused = parts
        .save_more_account(&txn, &supplier, blog, " ", unnamed)
        .await;
    let Err(PartRefusal::Invalid(problems)) = refused else {
        panic!("an account without a label is refused");
    };
    assert_eq!(problems[0].path, "label");
    txn.commit().await.expect("the end");

    assert_eq!(
        says(&acme, None).await.as_deref(),
        Ok("example.supplier with first-key")
    );
    assert_eq!(
        says(&acme, Some(shop)).await.as_deref(),
        Ok("example.supplier with shop-key")
    );
    assert_eq!(
        says(&acme, Some(blog)).await.as_deref(),
        Ok("example.supplier with blog-key")
    );
    assert_eq!(
        says(&birch, Some(shop)).await,
        Err(Unavailable::NotConnected),
        "another workspace"
    );
    let unknown = uuid::Uuid::from_u128(3);
    assert_eq!(
        says(&acme, Some(unknown)).await,
        Err(Unavailable::NotConnected)
    );

    let states = cx.plugins::<dyn Search>(&acme).await.expect("the plugins");
    let state = states.iter().find(|state| state.manifest.id == supplier);
    let labels: Vec<&str> = state
        .expect("the supplier")
        .more_accounts
        .iter()
        .map(|more| more.label.as_str())
        .collect();
    assert_eq!(labels, ["Shop", "Blog"]);

    let txn = db.tenant_txn(&acme).await.expect("a transaction");
    let removed = cx.parts().remove_more_account(&txn, &supplier, shop).await;
    removed.expect("removed");
    txn.commit().await.expect("the end");
    assert_eq!(
        says(&acme, Some(shop)).await,
        Err(Unavailable::NotConnected)
    );
    assert_eq!(
        says(&acme, Some(blog)).await.as_deref(),
        Ok("example.supplier with blog-key")
    );
}
