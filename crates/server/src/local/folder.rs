// SPDX-License-Identifier: Apache-2.0
//! The one folder an installation on a computer writes to.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use ever_pinler_core::env::{ConfigError, Env, EnvVar, Source};
use ever_pinler_core::secret::Secret;
use ever_pinler_http::random_text;
use serde::{Deserialize, Serialize};

pub(crate) const DATA_DIR: &str = "PINLER_DATA_DIR";
const KEY: &str = "secrets/local-access-key";
const RUNNING: &str = "run/server.json";

/// The folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFolder(PathBuf);

/// The folder cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{path} cannot be written: {reason}. PINLER_DATA_DIR names another folder.")]
pub struct FolderError {
    /// The file or folder.
    pub path: String,
    /// What the system says.
    pub reason: String,
}

/// The server that uses the folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RunningServer {
    /// Where its app is.
    pub address: SocketAddr,
    /// Its process.
    pub process_id: u32,
    /// Another one at every start.
    pub server_id: String,
}

impl DataFolder {
    /// This folder.
    #[must_use]
    pub const fn at(path: PathBuf) -> Self {
        Self(path)
    }

    /// The folder in `PINLER_DATA_DIR`, or the one this system has for the programs of one person.
    pub fn find<S: Source>(env: &Env<S>) -> Result<Self, ConfigError> {
        if let Some(set) = env.parse(DATA_DIR)? {
            return Ok(Self(set));
        }
        let usual = usual_folder(std::env::consts::OS, |name| of_the_system(env, name));
        usual
            .map(Self)
            .ok_or_else(|| ConfigError::Missing(DATA_DIR.to_owned()))
    }

    /// The key that only this person can read. The first one to ask makes it.
    pub(crate) fn access_key(&self) -> Result<Secret, FolderError> {
        match self.kept_key()? {
            Some(key) => Ok(key),
            None => self.new_key(),
        }
    }

    /// The same, when there is one.
    pub(crate) fn kept_key(&self) -> Result<Option<Secret>, FolderError> {
        let path = self.0.join(KEY);
        match std::fs::read_to_string(&path) {
            Ok(key) => Ok(Some(Secret::new(key.trim()))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(&path, &error)),
        }
    }

    fn new_key(&self) -> Result<Secret, FolderError> {
        let path = self.0.join(KEY);
        let key = random_text::<32>().map_err(|error| failed(&path, &format!("{error:?}")))?;
        write(&path, key.as_bytes())?;
        Ok(Secret::new(key))
    }

    /// Says which server uses the folder.
    pub(crate) fn note(&self, server: &RunningServer) -> Result<(), FolderError> {
        let path = self.0.join(RUNNING);
        let text = serde_json::to_vec(server).map_err(|error| failed(&path, &error))?;
        write(&path, &text)
    }

    /// The server that uses the folder, if one said so.
    pub(crate) fn running(&self) -> Option<RunningServer> {
        let text = std::fs::read(self.0.join(RUNNING)).ok()?;
        serde_json::from_slice(&text).ok()
    }

    /// Says that this server stopped. A later one may have the folder already.
    pub(crate) fn forget(&self, server: &RunningServer) {
        if self.running().as_ref() == Some(server)
            && let Err(error) = std::fs::remove_file(self.0.join(RUNNING))
        {
            tracing::warn!(%error, "the note about this server stays behind");
        }
    }
}

fn of_the_system<S: Source>(env: &Env<S>, name: &str) -> Option<PathBuf> {
    let variable = EnvVar::optional(name, "The folder of a person").kept_name();
    let declared = env.declared(&[variable]).ok()?;
    declared.get(name).map(PathBuf::from)
}

fn usual_folder(system: &str, named: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    match system {
        "windows" => Some(named("LOCALAPPDATA")?.join("Ever Pinler")),
        "macos" => Some(named("HOME")?.join("Library/Application Support/Ever Pinler")),
        _ => {
            let data = named("XDG_DATA_HOME").filter(|folder| folder.has_root());
            let data = data.or_else(|| Some(named("HOME")?.join(".local/share")));
            Some(data?.join("ever-pinler"))
        }
    }
}

/// Writes a file nobody else on the computer can read. On Windows the folder of the person sees to that.
fn write(path: &Path, text: &[u8]) -> Result<(), FolderError> {
    let folder = path.parent().unwrap_or(path);
    std::fs::create_dir_all(folder).map_err(|error| failed(folder, &error))?;
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(path).and_then(|mut file| file.write_all(text));
    written.map_err(|error| failed(path, &error))
}

fn failed(path: &Path, reason: &impl std::fmt::Display) -> FolderError {
    FolderError {
        path: path.display().to_string(),
        reason: reason.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn usual(system: &str, named: &[(&str, &str)]) -> Option<PathBuf> {
        usual_folder(system, |name| {
            let found = named.iter().find(|(known, _)| *known == name)?;
            Some(PathBuf::from(found.1))
        })
    }

    #[test]
    fn every_system_has_its_folder() {
        let home = ("HOME", "/home/ada");
        for (system, named, expected) in [
            (
                "windows",
                vec![("LOCALAPPDATA", "/local")],
                "/local/Ever Pinler",
            ),
            (
                "macos",
                vec![home],
                "/home/ada/Library/Application Support/Ever Pinler",
            ),
            ("linux", vec![home], "/home/ada/.local/share/ever-pinler"),
            (
                "linux",
                vec![home, ("XDG_DATA_HOME", "/data")],
                "/data/ever-pinler",
            ),
            (
                "linux",
                vec![home, ("XDG_DATA_HOME", "data")],
                "/home/ada/.local/share/ever-pinler",
            ),
        ] {
            assert_eq!(
                usual(system, &named),
                Some(PathBuf::from(expected)),
                "{system}"
            );
        }
        assert_eq!(usual("linux", &[]), None);
    }

    #[test]
    fn the_setting_wins() {
        let set = HashMap::from([(DATA_DIR.to_owned(), "/elsewhere".to_owned())]);
        let found = DataFolder::find(&Env::from_source(set)).expect("a folder");
        assert_eq!(found, DataFolder::at("/elsewhere".into()));
    }

    #[test]
    fn a_key_is_made_once_and_a_note_belongs_to_its_server() {
        let place = std::env::temp_dir().join(format!("pinler-folder-{}", std::process::id()));
        let folder = DataFolder::at(place.clone());
        assert_eq!(folder.kept_key(), Ok(None));
        let key = folder.access_key().expect("a key");
        assert_eq!(folder.access_key(), Ok(key));

        let server = |server_id: &str| RunningServer {
            address: "127.0.0.1:4311".parse().expect("an address"),
            process_id: 1,
            server_id: server_id.to_owned(),
        };
        folder.note(&server("second")).expect("a note");
        folder.forget(&server("first"));
        assert_eq!(folder.running(), Some(server("second")));
        folder.forget(&server("second"));
        assert_eq!(folder.running(), None);
        std::fs::remove_dir_all(place).expect("the folder of this test");
    }
}
