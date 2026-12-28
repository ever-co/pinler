// SPDX-License-Identifier: Apache-2.0
//! The suite every provider of [`Storage`] passes.
//!
//! A provider's test builds a [`Bench`] that gives an empty store each time it is asked, and [`provider`] runs every
//! promise below on it.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, Contract};
use ever_pinler_plugin_api::outbound::Bytes;
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{Listed, Listing, MOST_PER_PAGE, Put, Storage, StorageKey};

/// What a suite needs of the provider it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// A provider over a store that holds nothing yet.
    fn storage(&self) -> Arc<dyn Storage>;
}

fn call() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

fn key(text: &str) -> StorageKey {
    StorageKey::new(text).expect("a key")
}

async fn put(storage: &Arc<dyn Storage>, at: &str, bytes: &[u8]) {
    let put = Put {
        key: key(at),
        bytes: Bytes(bytes.to_vec()),
    };
    storage.put(&call(), put).await.expect("kept");
}

async fn get(storage: &Arc<dyn Storage>, at: &str) -> Option<Vec<u8>> {
    let found = storage.get(&call(), key(at)).await.expect("an answer");
    found.map(|bytes| bytes.0)
}

async fn list(storage: &Arc<dyn Storage>, prefix: &str, after: Option<&str>, limit: u16) -> Listed {
    let listing = Listing {
        prefix: prefix.to_owned(),
        after: after.map(key),
        limit,
    };
    storage.list(&call(), listing).await.expect("a page")
}

fn keys(listed: &Listed) -> Vec<&str> {
    listed.keys.iter().map(StorageKey::as_str).collect()
}

/// Everything below, one after the other, each on a store of its own.
pub async fn provider(bench: &impl Bench) {
    keeps_bytes_as_they_are(bench).await;
    a_second_put_replaces_the_first(bench).await;
    nothing_under_an_unknown_key(bench).await;
    delete_says_whether_there_was_one(bench).await;
    lists_by_prefix_in_order(bench).await;
    lists_page_by_page(bench).await;
    through_json(bench).await;
}

/// Any bytes come back as they went in: nothing, every byte value, a mebibyte.
pub async fn keeps_bytes_as_they_are(bench: &impl Bench) {
    let storage = bench.storage();
    let every_value: Vec<u8> = (0..=u8::MAX).collect();
    let large: Vec<u8> = (0..1024 * 1024)
        .map(|at: u32| u8::try_from(at % 251).expect("a byte"))
        .collect();
    put(&storage, "acme/empty", b"").await;
    put(&storage, "acme/every-value.bin", &every_value).await;
    put(&storage, "acme/covers/large.webp", &large).await;
    assert_eq!(get(&storage, "acme/empty").await, Some(Vec::new()));
    assert_eq!(
        get(&storage, "acme/every-value.bin").await,
        Some(every_value)
    );
    assert_eq!(get(&storage, "acme/covers/large.webp").await, Some(large));
}

/// Writing a key again replaces the file whole.
pub async fn a_second_put_replaces_the_first(bench: &impl Bench) {
    let storage = bench.storage();
    put(
        &storage,
        "acme/report.csv",
        b"first version, longer than the second",
    )
    .await;
    put(&storage, "acme/report.csv", b"second").await;
    assert_eq!(
        get(&storage, "acme/report.csv").await.as_deref(),
        Some(&b"second"[..])
    );
}

/// A key nobody wrote has nothing, and no error.
pub async fn nothing_under_an_unknown_key(bench: &impl Bench) {
    let storage = bench.storage();
    assert_eq!(get(&storage, "acme/never-written.txt").await, None);
    put(&storage, "acme/covers/a.webp", b"a").await;
    assert_eq!(get(&storage, "acme/covers").await, None);
}

/// Delete says whether there was a file, and the file is gone.
pub async fn delete_says_whether_there_was_one(bench: &impl Bench) {
    let storage = bench.storage();
    put(&storage, "acme/old.txt", b"old").await;
    let first = storage.delete(&call(), key("acme/old.txt")).await;
    let second = storage.delete(&call(), key("acme/old.txt")).await;
    assert_eq!((first, second), (Ok(true), Ok(false)));
    assert_eq!(get(&storage, "acme/old.txt").await, None);
}

/// The keys that start with a prefix, in the order of their bytes, and nothing of another prefix.
pub async fn lists_by_prefix_in_order(bench: &impl Bench) {
    let storage = bench.storage();
    for at in [
        "acme/b.txt",
        "acme/a/z.txt",
        "acme/a.txt",
        "acme-two/a.txt",
        "globex/a.txt",
    ] {
        put(&storage, at, b"x").await;
    }
    let acme = list(&storage, "acme/", None, MOST_PER_PAGE).await;
    assert_eq!(keys(&acme), ["acme/a.txt", "acme/a/z.txt", "acme/b.txt"]);
    assert!(!acme.more);
    let all = list(&storage, "", None, MOST_PER_PAGE).await;
    assert_eq!(all.keys.len(), 5);
    let none = list(&storage, "initech/", None, MOST_PER_PAGE).await;
    assert_eq!(
        none,
        Listed {
            keys: Vec::new(),
            more: false
        }
    );
}

/// A long listing comes page by page, each one starting after the last key of the one before.
pub async fn lists_page_by_page(bench: &impl Bench) {
    let storage = bench.storage();
    for number in 0..5 {
        put(&storage, &format!("acme/exports/{number}.zip"), b"x").await;
    }
    let first = list(&storage, "acme/exports/", None, 2).await;
    assert_eq!(keys(&first), ["acme/exports/0.zip", "acme/exports/1.zip"]);
    assert!(first.more);
    let second = list(&storage, "acme/exports/", Some("acme/exports/1.zip"), 2).await;
    assert_eq!(keys(&second), ["acme/exports/2.zip", "acme/exports/3.zip"]);
    let last = list(&storage, "acme/exports/", Some("acme/exports/3.zip"), 2).await;
    assert_eq!(keys(&last), ["acme/exports/4.zip"]);
    assert!(!last.more);
    let too_many = list(&storage, "acme/", None, u16::MAX).await;
    assert_eq!(too_many.keys.len(), 5);
}

/// Behind its JSON form it answers the same.
pub async fn through_json(bench: &impl Bench) {
    let endpoint = <dyn Storage as Contract>::endpoint(bench.storage());
    let remote = <dyn Storage as Contract>::remote(endpoint);
    let every_value: Vec<u8> = (0..=u8::MAX).collect();
    put(&remote, "acme/every-value.bin", &every_value).await;
    assert_eq!(
        get(&remote, "acme/every-value.bin").await,
        Some(every_value)
    );
    let listed = list(&remote, "acme/", None, 10).await;
    assert_eq!(keys(&listed), ["acme/every-value.bin"]);
    let deleted = remote.delete(&call(), key("acme/every-value.bin")).await;
    assert_eq!(deleted, Ok(true));
}
