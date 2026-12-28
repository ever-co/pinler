// SPDX-License-Identifier: Apache-2.0
//! The settings of a new installation, as the first start of Compose makes them.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

mod common;

use std::path::{Path, PathBuf};

use ever_pinler_core::env::Source as _;
use ever_pinler_core::env_file::EnvFile;
use ever_pinler_server::{ChangedSecrets, SetupError, set_up};
use serde_json::Value;

use crate::common::place;

/// The folder of a person and the one the containers share.
struct Folders {
    own: PathBuf,
    shared: PathBuf,
}

impl Folders {
    fn new(name: &str) -> Self {
        let place = place(name);
        let folders = Self {
            own: place.join("own"),
            shared: place.join("shared"),
        };
        for folder in [
            folders.own.clone(),
            folders.shared.join("server"),
            folders.shared.join("db"),
        ] {
            std::fs::create_dir_all(folder).expect("a folder");
        }
        folders
    }

    fn set_up(&self) -> Result<Vec<String>, SetupError> {
        set_up(&self.own, Some(&self.shared), ChangedSecrets::Refuse)
    }

    /// Another secret in the settings than the first start made.
    fn change(&self, name: &str, value: &str) {
        let settings = self.settings();
        let lines = settings.lines().map(|line| match line.split_once('=') {
            Some((found, _)) if found == name => format!("{name}={value}\n"),
            _ => format!("{line}\n"),
        });
        self.write_settings(&lines.collect::<String>());
    }

    fn value(&self, name: &str) -> String {
        let settings = EnvFile::parse(&self.settings()).expect("readable settings");
        settings.get(name).expect("a value")
    }

    fn copy(&self) -> String {
        text(&self.shared.join("server/settings.env"))
    }

    fn offered(&self) -> String {
        text(&self.own.join(".pinler/lines-for-env"))
    }

    fn settings(&self) -> String {
        text(&self.own.join(".env"))
    }

    fn write_settings(&self, text: &str) {
        std::fs::write(self.own.join(".env"), text).expect("a file");
    }

    fn key(&self) -> Option<String> {
        std::fs::read_to_string(self.own.join(".pinler/local-access-key")).ok()
    }
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).expect("a file")
}

const WRITTEN: [&str; 4] = [
    "PINLER_API_KEYS",
    "PINLER_CREDENTIALS_SECRET",
    "PINLER_POSTGRES_PASSWORD",
    "PINLER_WEB_SESSION_SECRET",
];

#[test]
fn a_new_installation_gets_its_secrets_and_a_key_to_sign_in_with() {
    let folders = Folders::new("setup-new");
    let said = folders.set_up().expect("settings");
    assert_eq!(
        said,
        [
            "Local sign-in key file: .pinler/local-access-key",
            "Configuration file: .env"
        ]
    );
    let settings = EnvFile::parse(&folders.settings()).expect("readable settings");
    assert_eq!(settings.names().collect::<Vec<_>>(), WRITTEN);
    let value = |name| settings.get(name).expect("a value");
    let keys: Value = serde_json::from_str(&value("PINLER_API_KEYS")).expect("JSON");
    let key = keys["local"].as_str().expect("a key").to_owned();
    assert_eq!(folders.key(), Some(format!("{key}\n")));
    let password = value("PINLER_POSTGRES_PASSWORD");
    let mut secrets = vec![
        key,
        password.clone(),
        value("PINLER_CREDENTIALS_SECRET"),
        value("PINLER_WEB_SESSION_SECRET"),
    ];
    for secret in &secrets {
        assert_eq!(secret.len(), 43, "32 bytes in base64");
    }
    secrets.sort_unstable();
    secrets.dedup();
    assert_eq!(secrets.len(), 4, "each its own");
    let copy = text(&folders.shared.join("server/settings.env"));
    assert_eq!(copy, folders.settings());
    assert_eq!(text(&folders.shared.join("db/password")), password);
}

#[test]
fn settings_that_are_there_stay_and_the_key_file_is_written_again() {
    let folders = Folders::new("setup-again");
    folders.set_up().expect("settings");
    let first = folders.settings();
    folders.write_settings(&(first.clone() + "SERPAPI_KEY=made-up\n"));
    std::fs::remove_file(folders.own.join(".pinler/local-access-key")).expect("the key file");
    folders.set_up().expect("the same settings");
    assert_eq!(folders.settings(), first + "SERPAPI_KEY=made-up\n");
    assert!(folders.key().is_some());
    let copy = text(&folders.shared.join("server/settings.env"));
    assert!(copy.contains("SERPAPI_KEY=made-up"), "the server gets it");
}

#[test]
fn a_settings_file_that_is_gone_comes_back_with_its_secrets() {
    let folders = Folders::new("setup-gone");
    folders.set_up().expect("settings");
    let first = folders.settings();
    std::fs::remove_file(folders.own.join(".env")).expect("the settings");
    let said = folders.set_up().expect("the same settings");
    assert!(said[0].starts_with(".env was gone."), "{said:?}");
    assert_eq!(folders.settings(), first);
}

#[test]
fn settings_written_by_hand_are_not_changed_and_the_lines_they_lack_are_offered() {
    let folders = Folders::new("setup-by-hand");
    folders.write_settings("SERPAPI_KEY=made-up\n");
    let refused = folders.set_up().expect_err("no secrets").to_string();
    for name in WRITTEN {
        assert!(refused.contains(name), "{refused}");
    }
    assert_eq!(folders.settings(), "SERPAPI_KEY=made-up\n");
    assert!(folders.key().is_none());
    let copy = folders.shared.join("server/settings.env");
    assert!(!copy.exists(), "the server gets nothing half");

    let offered = text(&folders.own.join(".pinler/lines-for-env"));
    folders.write_settings(&("SERPAPI_KEY=made-up\n".to_owned() + &offered));
    folders.set_up().expect("now it has everything");
    assert!(folders.key().is_some());
    let offered = folders.own.join(".pinler/lines-for-env");
    assert!(!offered.exists(), "nobody needs its secrets any more");
}

const CREDENTIALS: &str = "PINLER_CREDENTIALS_SECRET";
const PASSWORD: &str = "PINLER_POSTGRES_PASSWORD";

#[test]
fn other_secrets_never_replace_those_the_installation_works_with_unseen() {
    let folders = Folders::new("setup-other");
    folders.set_up().expect("settings");
    let first = folders.settings();
    for name in [CREDENTIALS, PASSWORD] {
        let right = folders.value(name);
        folders.change(name, "made-up-by-another-setup");
        let refused = folders.set_up().expect_err("another secret").to_string();
        let expected = format!(
            "These settings in .env are gone or are not the ones this installation works with: {name}."
        );
        assert!(refused.starts_with(&expected), "{refused}");
        assert!(!refused.contains(&right), "it shows the secret");
        assert_eq!(folders.copy(), first, "the last copy stays");
        assert_eq!(folders.offered(), format!("{name}={right}\n"));
        folders.write_settings(&first);
    }
    folders.set_up().expect("the right ones are back");
}

#[test]
fn a_secret_that_got_lost_is_offered_as_it_was() {
    let folders = Folders::new("setup-lost-line");
    folders.set_up().expect("settings");
    let first = folders.settings();
    let right = folders.value(CREDENTIALS);
    let without = first.lines().filter(|line| !line.starts_with(CREDENTIALS));
    folders.write_settings(
        &without
            .map(|line| line.to_owned() + "\n")
            .collect::<String>(),
    );
    let refused = folders.set_up().expect_err("a line is missing").to_string();
    let expected = "They hold the secrets this installation works with.";
    assert!(refused.ends_with(expected), "{refused}");
    assert_eq!(folders.offered(), format!("{CREDENTIALS}={right}\n"));
    assert_eq!(folders.copy(), first);
}

#[test]
fn a_secret_changed_on_purpose_is_taken() {
    let folders = Folders::new("setup-on-purpose");
    folders.set_up().expect("settings");
    let before = folders.value(CREDENTIALS);
    folders.change(CREDENTIALS, "the-next-one");
    let with_before = folders.settings() + &format!("{CREDENTIALS}_BEFORE={before}\n");
    folders.write_settings(&with_before);
    folders.set_up().expect("the one before is named");
    assert_eq!(folders.copy(), with_before);

    // Nobody can see here whether every account was sealed again, so the one before does not go unseen either.
    let without = with_before.replace(&format!("{CREDENTIALS}_BEFORE={before}\n"), "");
    folders.write_settings(&without);
    let refused = folders
        .set_up()
        .expect_err("the one before is gone")
        .to_string();
    assert!(
        refused.contains(&format!("works with: {CREDENTIALS}_BEFORE.")),
        "{refused}"
    );
    assert_eq!(
        folders.offered(),
        format!("{CREDENTIALS}_BEFORE={before}\n")
    );
    assert_eq!(folders.copy(), with_before, "the last copy stays");

    // A second change has no place for the first of the three.
    let third = format!("{CREDENTIALS}_BEFORE=the-next-one\n");
    folders.write_settings(&(without.clone() + &third));
    folders.change(CREDENTIALS, "the-third-one");
    folders.set_up().expect_err("the first one would be lost");
    let offered = format!("{CREDENTIALS}=the-next-one\n{CREDENTIALS}_BEFORE={before}\n");
    assert_eq!(folders.offered(), offered);
    assert_eq!(folders.copy(), with_before);

    folders.write_settings(&without);
    let accepted = set_up(&folders.own, Some(&folders.shared), ChangedSecrets::Accept);
    accepted.expect("somebody said so");
    assert_eq!(folders.copy(), without);

    folders.change(PASSWORD, "changed-in-the-database-too");
    folders.set_up().expect_err("nobody said so");
    let accepted = set_up(&folders.own, Some(&folders.shared), ChangedSecrets::Accept);
    accepted.expect("now somebody did");
    let password = text(&folders.shared.join("db/password"));
    assert_eq!(password, "changed-in-the-database-too");
}

#[test]
fn no_new_secrets_are_made_beside_a_database_that_is_there() {
    let folders = Folders::new("setup-database");
    // As the image of Postgres makes it before its first start.
    let data = folders.shared.join("database/19/docker");
    std::fs::create_dir_all(&data).expect("a folder");
    folders.set_up().expect("an empty folder is no database");
    let first = folders.settings();
    std::fs::write(data.join("PG_VERSION"), "19\n").expect("a file");
    folders.set_up().expect("its settings are there");

    std::fs::remove_file(folders.own.join(".env")).expect("the settings");
    std::fs::remove_file(folders.shared.join("server/settings.env")).expect("the copy");
    let refused = folders.set_up().expect_err("no settings").to_string();
    assert!(
        refused.starts_with("There is a database of Pinler here"),
        "{refused}"
    );
    assert!(!folders.own.join(".env").exists());
    let without = first.lines().filter(|line| !line.starts_with(PASSWORD));
    let without = without.map(|line| line.to_owned() + "\n");
    folders.write_settings(&without.collect::<String>());
    let refused = folders.set_up().expect_err("its password is lost");
    assert!(
        matches!(refused, SetupError::DatabaseWithoutSettings),
        "{refused}"
    );
    folders.write_settings(&first);
    folders.set_up().expect("its settings are back");
}

#[test]
fn a_value_that_compose_or_the_database_reads_in_another_way_is_refused() {
    let folders = Folders::new("setup-values");
    folders.set_up().expect("settings");
    let first = folders.settings();
    for (line, sentence) in [
        (
            "PINLER_SMTP_PASSWORD=ab$cd",
            ".env: the value of PINLER_SMTP_PASSWORD holds a $, and Compose puts a variable in its place.",
        ),
        (
            "PINLER_POSTGRES_PASSWORD='ab$cd'",
            ".env: PINLER_POSTGRES_PASSWORD may hold letters, digits and - _ . ~ only.",
        ),
    ] {
        folders.write_settings(&format!("{first}{line}\n"));
        let refused = folders.set_up().expect_err(line).to_string();
        assert!(refused.starts_with(sentence), "{refused}");
        assert_eq!(folders.copy(), first);
    }
    folders.write_settings(&format!("{first}PINLER_SMTP_PASSWORD='ab$cd'\n"));
    folders
        .set_up()
        .expect("in single quotes it is the same for both");
}

#[test]
fn a_demo_that_is_switched_off_is_no_way_to_sign_in() {
    let folders = Folders::new("setup-demo");
    let settings = "PINLER_DEMO=false\nPINLER_WEB_SESSION_SECRET=a\nPINLER_CREDENTIALS_SECRET=a\n\
         PINLER_POSTGRES_PASSWORD=a\n";
    folders.write_settings(settings);
    let refused = folders.set_up().expect_err("no key").to_string();
    assert!(
        refused.starts_with(".env has no PINLER_API_KEYS."),
        "{refused}"
    );
    folders.write_settings(&settings.replace("false", "true"));
    folders.set_up().expect("everybody looks at a demo");
}

#[test]
fn an_address_that_names_another_port_than_the_app_has_is_said() {
    let folders = Folders::new("setup-address");
    folders.set_up().expect("settings");
    let first = folders.settings();
    for (lines, is_said) in [
        (
            "PINLER_PUBLIC_URL=http://localhost:4311\nPINLER_WEB_PORT=5311\n",
            true,
        ),
        ("PINLER_PUBLIC_URL=http://localhost:5311\n", true),
        (
            "PINLER_PUBLIC_URL=http://localhost:5311\nPINLER_WEB_PORT=5311\n",
            false,
        ),
        ("PINLER_PUBLIC_URL=http://localhost:4311\n", false),
        (
            "PINLER_PUBLIC_URL=https://pinler.example\nPINLER_WEB_PORT=5311\n",
            false,
        ),
        ("PINLER_WEB_PORT=5311\n", false),
    ] {
        folders.write_settings(&(first.clone() + lines));
        let said = folders.set_up().expect("settings");
        let found = said
            .iter()
            .any(|line| line.starts_with("PINLER_PUBLIC_URL in .env names"));
        assert_eq!(found, is_said, "{lines}");
    }
}

#[test]
fn without_containers_the_address_is_written_as_the_old_setup_did() {
    let folders = Folders::new("setup-alone");
    let done = set_up(&folders.own, None, ChangedSecrets::Refuse);
    done.expect("settings");
    assert_eq!(folders.value("PINLER_PUBLIC_URL"), "http://localhost:4311");
}

#[test]
fn where_people_sign_in_another_way_no_key_is_asked_for() {
    let folders = Folders::new("setup-accounts");
    folders.write_settings(concat!(
        "PINLER_AUTH_SECRET=made-up\n",
        "PINLER_WEB_SESSION_SECRET=made-up\n",
        "PINLER_CREDENTIALS_SECRET=made-up\n",
        "PINLER_POSTGRES_PASSWORD=made-up\n",
    ));
    let said = folders.set_up().expect("enough settings");
    assert_eq!(said, ["Configuration file: .env"]);
    assert!(folders.key().is_none());
}

#[test]
fn what_cannot_be_read_is_named_and_not_shown() {
    let folders = Folders::new("setup-wrong");
    for (settings, sentence) in [
        (
            "PINLER_API_KEYS=made-up",
            ".env: PINLER_API_KEYS is no JSON object that gives each workspace its key.",
        ),
        ("A=1\nmade-up", ".env: line 2 is no NAME=value."),
    ] {
        folders.write_settings(settings);
        let refused = folders.set_up().expect_err("a wrong file").to_string();
        assert_eq!(refused, sentence);
    }
}

#[cfg(unix)]
#[test]
fn only_the_owner_reads_what_is_secret() {
    use std::os::unix::fs::PermissionsExt as _;

    let folders = Folders::new("setup-private");
    folders.set_up().expect("settings");
    let (own, shared) = (&folders.own, &folders.shared);
    for (path, wanted) in [
        (own.join(".env"), 0o600),
        (own.join(".pinler"), 0o700),
        (own.join(".pinler/local-access-key"), 0o600),
        (shared.join("server/settings.env"), 0o600),
        (shared.join("db/password"), 0o444),
    ] {
        let found = std::fs::metadata(&path).expect("it is there").permissions();
        assert_eq!(found.mode() & 0o777, wanted, "{}", path.display());
    }
}
