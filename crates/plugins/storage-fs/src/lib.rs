// SPDX-License-Identifier: Apache-2.0
//! Stored files in one folder the operator names in `PINLER_FILES_DIR`, through the folder the host grants.
//!
//! The folder holds one file per key, side by side: each `/` of the key is a `~` in the name of the file, so
//! `acme/covers/first-light.webp` is `acme~covers~first-light.webp`. No key holds a `~`, so the way back is sure, and
//! every key is a valid name on every disk. A file is written beside its place and moved there, so a reader never sees
//! half of it. The folder has to exist; a desktop or a server that keeps its data in one root makes it there.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::Capability;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::{Folder, HostHandle, WriteMode};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::Bytes;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_storage_api::failure::codes;
use ever_pinler_storage_api::{Listed, Listing, Put, Storage, StorageKey, page};

/// The folder of the files.
pub const FILES_DIR: &str = "PINLER_FILES_DIR";

/// Stands for `/` in the name of a file.
const SEPARATOR: &str = "~";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct StorageFs;

#[async_trait]
impl Plugin for StorageFs {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.storage.fs"),
            "Files in a folder",
            "Keeps uploads and the files the product writes in one folder of the server.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn Storage>()
        .env(EnvVar::optional(
            FILES_DIR,
            "The folder that keeps uploads and the files the product writes. It has to exist.",
        ))
        .capability(Capability::Folder(FILES_DIR.to_owned()))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn Storage>(|host| {
            let folder = folder_of(&host)?;
            Ok(Arc::new(FolderStorage { folder }))
        });
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        folder_of(host).map(|_| ())
    }
}

fn folder_of(host: &HostHandle) -> Answer<Arc<dyn Folder>> {
    let not_set = |_| CallError::halt(codes::NOT_SET_UP, format!("{FILES_DIR} is not set"));
    host.folder().cloned().map_err(not_set)
}

struct FolderStorage {
    folder: Arc<dyn Folder>,
}

fn file_name(key: &StorageKey) -> String {
    key.as_str().replace('/', SEPARATOR)
}

fn key_of(file_name: &str) -> Option<StorageKey> {
    let key = file_name.replace(SEPARATOR, "/");
    StorageKey::new(key).ok()
}

/// A failure of the disk that another try may mend says so with the code of the contract.
fn unavailable(error: CallError) -> CallError {
    if error.kind == Failure::Retry {
        return CallError::retry(codes::UNAVAILABLE, error.log);
    }
    error
}

#[async_trait]
impl Storage for FolderStorage {
    async fn put(&self, _: &Call, put: Put) -> Answer<Nothing> {
        let name = file_name(&put.key);
        let written = self
            .folder
            .write(&name, &put.bytes.0, WriteMode::Replace)
            .await;
        written.map_err(unavailable)?;
        Ok(Nothing {})
    }

    async fn get(&self, _: &Call, key: StorageKey) -> Answer<Option<Bytes>> {
        let read = self.folder.read(&file_name(&key)).await;
        Ok(read.map_err(unavailable)?.map(Bytes))
    }

    async fn delete(&self, _: &Call, key: StorageKey) -> Answer<bool> {
        let removed = self.folder.remove(&file_name(&key)).await;
        removed.map_err(unavailable)
    }

    async fn list(&self, _: &Call, listing: Listing) -> Answer<Listed> {
        let names = self.folder.names().await.map_err(unavailable)?;
        let keys = names.iter().filter_map(|name| key_of(name));
        Ok(page(&listing, keys))
    }
}
