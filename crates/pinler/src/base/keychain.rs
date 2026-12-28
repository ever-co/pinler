// SPDX-License-Identifier: Apache-2.0
//! The keychain of the system on Windows and macOS. Other systems have none here, and their keys stay in a file only the
//! person can read.

/// The keychain did not do what was asked.
#[derive(Debug)]
pub(crate) struct Refused;

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod system {
    use std::sync::{Arc, LazyLock};

    use keyring_core::{CredentialStore, Entry, Error};

    use super::Refused;

    const SERVICE: &str = "pinler";

    static STORE: LazyLock<Option<Arc<CredentialStore>>> = LazyLock::new(open);

    #[cfg(target_os = "windows")]
    fn open() -> Option<Arc<CredentialStore>> {
        let store: Arc<CredentialStore> = windows_native_keyring_store::Store::new().ok()?;
        Some(store)
    }

    #[cfg(target_os = "macos")]
    fn open() -> Option<Arc<CredentialStore>> {
        let store: Arc<CredentialStore> =
            apple_native_keyring_store::keychain::Store::new().ok()?;
        Some(store)
    }

    fn entry(name: &str) -> Result<Entry, Refused> {
        let store = STORE.as_ref().ok_or(Refused)?;
        Entry::new_in_store(store, SERVICE, name).map_err(|_| Refused)
    }

    /// Keeps a key and reads it back: a keychain that cannot give it back is no keychain.
    pub(crate) fn keep(name: &str, key: &str) -> Result<(), Refused> {
        let entry = entry(name)?;
        entry.set_password(key).map_err(|_| Refused)?;
        let read = entry.get_password().map_err(|_| Refused)?;
        if read == key { Ok(()) } else { Err(Refused) }
    }

    /// The key kept under a name. None: there is none.
    pub(crate) fn read(name: &str) -> Result<Option<String>, Refused> {
        match entry(name)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(Refused),
        }
    }

    /// Forgets the key kept under a name. One that is not there is forgotten too.
    pub(crate) fn forget(name: &str) -> Result<(), Refused> {
        match entry(name)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err(Refused),
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the same signatures as the keychains of Windows and macOS"
)]
mod system {
    use super::Refused;

    /// There is no keychain here, so the key goes to the file.
    pub(crate) const fn keep(_name: &str, _key: &str) -> Result<(), Refused> {
        Err(Refused)
    }

    /// Nothing is ever kept here.
    pub(crate) const fn read(_name: &str) -> Result<Option<String>, Refused> {
        Ok(None)
    }

    /// Nothing is ever kept here.
    pub(crate) const fn forget(_name: &str) -> Result<(), Refused> {
        Ok(())
    }
}

pub(crate) use system::{forget, keep, read};
