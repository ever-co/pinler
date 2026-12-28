// SPDX-License-Identifier: Apache-2.0
//! What the program remembers between two commands: the sign-ins, which one is in use and its project. Never a key.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use url::{Host, Url};

use super::failure::{Failure, Outcome};
use super::files::{self, Readers};
use super::keys::Keeper;

const FILE: &str = "settings.json";
/// The hosted server.
pub(crate) const HOSTED: &str = "https://api.pinler.com";

/// One saved sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignIn {
    /// The server its key is for.
    pub(crate) server: Url,
    /// Where the key is kept.
    pub(crate) keeper: Keeper,
    /// The workspace to name in each request, when there is one to name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) workspace: Option<String>,
    /// The project that commands use when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) project: Option<SavedProject>,
}

/// The project a person chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedProject {
    /// Its id.
    pub(crate) id: String,
    /// Its name, to show without asking the server.
    pub(crate) name: String,
    /// Its site.
    pub(crate) domain: String,
}

/// The settings file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Settings {
    /// The name of the sign-in in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) current: Option<String>,
    /// The sign-ins by name.
    #[serde(default)]
    pub(crate) sign_ins: BTreeMap<String, SignIn>,
}

impl Settings {
    fn path(config: &Path) -> PathBuf {
        config.join(FILE)
    }

    /// Reads the file. One that is not there yet is empty.
    pub(crate) fn load(config: &Path) -> Outcome<Self> {
        let path = Self::path(config);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => {
                let what = format!("{} cannot be read: {error}", path.display());
                return Err(Failure::local(what));
            }
        };
        serde_json::from_str(&text).map_err(|error| {
            Failure::local(format!("{} is damaged: {error}", path.display()))
                .next("Repair or remove the file, then run `pinler login`.")
        })
    }

    /// Writes the file.
    pub(crate) fn save(&self, config: &Path) -> Outcome {
        let path = Self::path(config);
        let text = serde_json::to_string_pretty(self).unwrap_or_default() + "\n";
        files::write(&path, &text, Readers::Owner).map_err(|error| {
            let what = format!("{} could not be written: {error}", path.display());
            Failure::local(what)
        })
    }

    /// The sign-in in use, with its name.
    pub(crate) fn in_use(&self) -> Option<(&str, &SignIn)> {
        let name = self.current.as_deref()?;
        self.sign_ins.get(name).map(|one| (name, one))
    }

    /// The names of the sign-ins, for a sentence.
    pub(crate) fn names(&self) -> String {
        let names: Vec<_> = self.sign_ins.keys().map(String::as_str).collect();
        names.join(", ")
    }
}

/// The address of a server as a person types it: without a scheme, with `/v1`, with a slash at the end.
pub(crate) fn server_address(typed: &str) -> Outcome<Url> {
    let wrong = || {
        Failure::usage(format!("`{typed}` is not the address of a server."))
            .next(format!("Give it as {HOSTED}."))
    };
    let typed = typed.trim();
    let has_scheme = typed.contains("://");
    let is_near = ["localhost", "127.", "[::1]"]
        .iter()
        .any(|near| typed.starts_with(near));
    let scheme = match (has_scheme, is_near) {
        (true, _) => "",
        (false, true) => "http://",
        (false, false) => "https://",
    };
    let mut address: Url = format!("{scheme}{typed}").parse().map_err(|_| wrong())?;
    let is_web = matches!(address.scheme(), "http" | "https") && address.has_host();
    if !is_web || !address.username().is_empty() || address.password().is_some() {
        return Err(wrong());
    }
    let path = address.path().trim_end_matches('/');
    let path = path.strip_suffix("/v1").unwrap_or(path).to_owned();
    address.set_path(&path);
    address.set_query(None);
    address.set_fragment(None);
    Ok(address)
}

/// Whether a key may travel to this address: encrypted, or without leaving the computer.
pub(crate) fn is_safe_for_keys(server: &Url) -> bool {
    if server.scheme() == "https" {
        return true;
    }
    match server.host() {
        Some(Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// The name a server gives a sign-in when the person gave none.
pub(crate) fn name_of(server: &Url) -> String {
    let host = server.host_str().unwrap_or("pinler");
    match server.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_the_way_people_type_it() {
        for (typed, meant) in [
            ("https://api.example.com", "https://api.example.com/"),
            ("api.example.com/v1/", "https://api.example.com/"),
            ("localhost:4310", "http://localhost:4310/"),
            ("http://127.0.0.1:4310/v1", "http://127.0.0.1:4310/"),
            (
                "https://example.com/pinler/v1?x=1",
                "https://example.com/pinler",
            ),
        ] {
            let address = server_address(typed).expect(typed);
            assert_eq!(address.as_str(), meant, "{typed}");
        }
        for typed in ["", "ftp://example.com", "https://me:word@example.com"] {
            assert!(server_address(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn a_key_travels_encrypted_or_stays_on_the_computer() {
        for (address, is_safe) in [
            ("https://api.example.com", true),
            ("http://localhost:4310", true),
            ("http://127.0.0.1:4310", true),
            ("http://[::1]:4310", true),
            ("http://api.example.com", false),
            ("http://10.0.0.7:4310", false),
        ] {
            let address: Url = address.parse().expect("an address");
            assert_eq!(is_safe_for_keys(&address), is_safe, "{address}");
        }
    }

    #[test]
    fn settings_are_read_back() {
        let folder = tempfile::tempdir().expect("a folder");
        let nothing = Settings::load(folder.path()).expect("empty");
        assert_eq!(nothing, Settings::default());
        let mut settings = nothing;
        let server = server_address("https://api.example.com").expect("an address");
        assert_eq!(name_of(&server), "api.example.com");
        settings.current = Some("acme".to_owned());
        settings.sign_ins.insert(
            "acme".to_owned(),
            SignIn {
                server,
                keeper: Keeper::File,
                workspace: None,
                project: None,
            },
        );
        settings.save(folder.path()).expect("saved");
        let read = Settings::load(folder.path()).expect("readable");
        assert_eq!(read, settings);
        assert_eq!(read.in_use().map(|(name, _)| name), Some("acme"));
    }
}
