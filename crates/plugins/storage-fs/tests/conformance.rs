// SPDX-License-Identifier: Apache-2.0
//! The plugin over a real folder of this machine. The host's own folder is crate-private, so the test grants one that
//! works the same way: a file written beside its place and moved there, names ending with `.part` left out.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use ever_pinler_core::capability::Capability;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, CallError, Failure};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::{Folder, HostHandle, WriteMode};
use ever_pinler_plugin_api::outbound::Bytes;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_storage_fs::{FILES_DIR, StorageFs};
use ever_pinler_storage_api::testing::conformance::{self, Bench};
use ever_pinler_storage_api::{Put, Storage, StorageKey};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};

struct TestFolder(PathBuf);

/// The ending of a file being written.
const WRITING: &str = ".part";

fn failed(error: &std::io::Error) -> CallError {
    CallError::retry("not_done", error.to_string())
}

#[async_trait]
impl Folder for TestFolder {
    async fn write(&self, file_name: &str, bytes: &[u8], mode: WriteMode) -> Answer<()> {
        assert_eq!(mode, WriteMode::Replace);
        let beside = self.0.join(format!("{file_name}{WRITING}"));
        std::fs::write(&beside, bytes).map_err(|error| failed(&error))?;
        std::fs::rename(&beside, self.0.join(file_name)).map_err(|error| failed(&error))
    }

    async fn read(&self, file_name: &str) -> Answer<Option<Vec<u8>>> {
        match std::fs::read(self.0.join(file_name)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(&error)),
        }
    }

    async fn remove(&self, file_name: &str) -> Answer<bool> {
        match std::fs::remove_file(self.0.join(file_name)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(failed(&error)),
        }
    }

    async fn names(&self) -> Answer<Vec<String>> {
        let entries = std::fs::read_dir(&self.0).map_err(|error| failed(&error))?;
        let names = entries.map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .into_string()
                .expect("a name")
        });
        Ok(names.filter(|name| !name.ends_with(WRITING)).collect())
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

static FOLDERS: AtomicU32 = AtomicU32::new(0);

/// An empty folder of its own under the folder for temporary files.
fn folder() -> Arc<TestFolder> {
    let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
    let name = format!("pinler-storage-fs-{}-{number}", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&path).expect("a folder");
    Arc::new(TestFolder(path))
}

fn provider(folder: Option<Arc<TestFolder>>) -> Answer<Arc<dyn Storage>> {
    let manifest = StorageFs.manifest();
    let mut host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)));
    if let Some(folder) = folder {
        host = host.folder(folder);
    }
    let mut registrar = Registrar::default();
    StorageFs.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let built = (registration.factory)(host.build())?;
    Ok(built.get::<dyn Storage>().expect("storage"))
}

struct FsBench;

#[async_trait]
impl Bench for FsBench {
    fn storage(&self) -> Arc<dyn Storage> {
        provider(Some(folder())).expect("a provider")
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_storage() {
    conformance::provider(&FsBench).await;
}

#[tokio::test]
async fn each_key_is_one_file_side_by_side_in_the_folder() {
    let folder = folder();
    let storage = provider(Some(folder.clone())).expect("a provider");
    let call = call_in(&two_workspaces()[0]);
    let put = Put {
        key: StorageKey::new("acme/covers/first-light.webp").expect("a key"),
        bytes: Bytes(b"made-up image".to_vec()),
    };
    storage.put(&call, put).await.expect("kept");
    let on_disk = std::fs::read(folder.0.join("acme~covers~first-light.webp")).expect("the file");
    assert_eq!(on_disk, b"made-up image");
    std::fs::write(folder.0.join("notes written by hand.txt"), b"x").expect("a file");
    std::fs::write(folder.0.join("acme~report.csv.part"), b"half").expect("a file");
    let listing = ever_pinler_storage_api::Listing {
        prefix: String::new(),
        after: None,
        limit: 10,
    };
    let listed = storage.list(&call, listing).await.expect("a page");
    let keys: Vec<&str> = listed.keys.iter().map(StorageKey::as_str).collect();
    assert_eq!(keys, ["acme/covers/first-light.webp"]);
}

#[test]
fn without_a_folder_it_says_which_variable_to_set() {
    let error = provider(None).err().expect("refused");
    assert_eq!(error.kind, Failure::Halt);
    assert_eq!(&*error.code, "storage_not_set_up");
    assert_eq!(error.log, "PINLER_FILES_DIR is not set");
}

#[test]
fn the_plugin_declares_its_folder() {
    let manifest = StorageFs.manifest();
    assert_eq!(
        manifest.problems(&Version::new(0, 1, 0)),
        Vec::<String>::new()
    );
    assert_eq!(registration_problems(&StorageFs), Vec::<String>::new());
    let names: Vec<&str> = manifest
        .env
        .iter()
        .map(|variable| variable.name.as_str())
        .collect();
    assert_eq!(names, [FILES_DIR]);
    assert_eq!(
        manifest.capabilities,
        [Capability::Folder(FILES_DIR.to_owned())]
    );
}
