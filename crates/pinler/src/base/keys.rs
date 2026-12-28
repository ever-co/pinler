// SPDX-License-Identifier: Apache-2.0
//! Keys of the saved sign-ins: in the keychain of the system, or in a file only the person can read.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ever_pinler_core::secret::Secret;
use serde::{Deserialize, Serialize};

use super::failure::{Failure, Outcome};
use super::files::{self, Readers};
use super::keychain;

const FILE: &str = "keys.json";

/// Where a key is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Keeper {
    /// The keychain of the system.
    Keychain,
    /// A file only the person can read.
    File,
}

impl Keeper {
    /// The words for a person.
    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Keychain => "the keychain of this computer",
            Self::File => "a file only you can read",
        }
    }
}

/// The kept keys.
#[derive(Debug, Clone)]
pub(crate) struct Keys {
    file: PathBuf,
    keychain: bool,
}

impl Keys {
    /// The keys beside the settings in `config`. `keychain` says whether the keychain of the system may be used.
    pub(crate) fn beside(config: &Path, keychain: bool) -> Self {
        Self {
            file: config.join(FILE),
            keychain,
        }
    }

    /// Keeps a key under the name of its sign-in and says where.
    pub(crate) fn keep(&self, name: &str, key: &Secret) -> Outcome<Keeper> {
        if self.keychain && keychain::keep(name, key.reveal()).is_ok() {
            self.change(|kept| {
                kept.remove(name);
            })?;
            return Ok(Keeper::Keychain);
        }
        self.change(|kept| {
            kept.insert(name.to_owned(), key.reveal().to_owned());
        })?;
        Ok(Keeper::File)
    }

    /// The key of a sign-in. None: it is no longer there.
    pub(crate) fn read(&self, name: &str, keeper: Keeper) -> Outcome<Option<Secret>> {
        if keeper == Keeper::File {
            return Ok(self.load()?.remove(name).map(Secret::new));
        }
        match keychain::read(name) {
            Ok(key) => Ok(key.map(Secret::new)),
            Err(keychain::Refused) => Err(Failure::local(
                "The keychain of this computer did not give the key.",
            )
            .next("Unlock it and try again, or set PINLER_API_KEY for this command.")),
        }
    }

    /// Forgets the key of a sign-in. A key that is not there any more is forgotten too.
    pub(crate) fn forget(&self, name: &str, keeper: Keeper) -> Outcome {
        if keeper == Keeper::File {
            return self.change(|kept| {
                kept.remove(name);
            });
        }
        match keychain::forget(name) {
            Ok(()) => Ok(()),
            Err(keychain::Refused) => Err(Failure::local(
                "The keychain of this computer did not let the key go.",
            )
            .next("Unlock it and try again.")),
        }
    }

    fn change(&self, change: impl FnOnce(&mut BTreeMap<String, String>)) -> Outcome {
        let before = self.load()?;
        let mut after = before.clone();
        change(&mut after);
        if after == before {
            return Ok(());
        }
        let text = serde_json::to_string_pretty(&after).unwrap_or_default();
        files::write(&self.file, &text, Readers::Owner).map_err(|error| {
            Failure::local(format!(
                "The key could not be saved to {}: {error}",
                self.file.display()
            ))
        })
    }

    fn load(&self) -> Outcome<BTreeMap<String, String>> {
        let text = match fs::read_to_string(&self.file) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Err(error) => {
                let what = format!("{} cannot be read: {error}", self.file.display());
                return Err(Failure::local(what));
            }
        };
        // The text holds keys, so the reason it cannot be read is not quoted.
        serde_json::from_str(&text).map_err(|_| {
            Failure::local(format!("{} is damaged.", self.file.display()))
                .next("Remove the file, then run `pinler login` again.")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(folder: &tempfile::TempDir) -> Keys {
        Keys::beside(folder.path(), false)
    }

    #[test]
    fn a_key_in_the_file_is_read_back_and_forgotten() {
        let folder = tempfile::tempdir().expect("a folder");
        let keys = keys(&folder);
        let keeper = keys.keep("acme", &Secret::new("made-up")).expect("kept");
        assert_eq!(keeper, Keeper::File);
        let read = keys.read("acme", keeper).expect("readable");
        assert_eq!(read, Some(Secret::new("made-up")));
        keys.forget("acme", keeper).expect("forgotten");
        assert_eq!(keys.read("acme", keeper).expect("readable"), None);
    }

    #[test]
    fn a_damaged_file_is_named_and_not_quoted() {
        let folder = tempfile::tempdir().expect("a folder");
        std::fs::write(folder.path().join(FILE), "{\"acme\": \"made-up").expect("written");
        let failure = keys(&folder)
            .read("acme", Keeper::File)
            .expect_err("it is damaged");
        assert!(failure.message.contains(FILE));
        assert!(!failure.message.contains("made-up"));
    }
}
