// SPDX-License-Identifier: Apache-2.0
//! The command `setup`: the settings of a new installation.
//!
//! It writes the same two files as `scripts/setup.mjs`, and each takes over the files of the other: `.env` with the
//! secrets and the address of the installation, and the key a person signs in with. A `.env` that is there is never
//! changed. The containers of Compose cannot read a private file of the person who runs them, so they get a copy, made
//! again at every start.
//!
//! What is saved opens only with the secrets it was saved with, and the copy can be the last place that has them. So it
//! is never written over by other ones unseen, and no new ones are made beside a database that is there.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use ever_pinler_core::env::Source;
use ever_pinler_core::env_file::{EnvFile, WrongLine};
use ever_pinler_http::random_text;
use serde_json::{Value, json};
use url::Url;

const SETTINGS: &str = ".env";
const PRIVATE: &str = ".pinler";
const KEY_FILE: &str = ".pinler/local-access-key";
const TO_ADD: &str = ".pinler/lines-for-env";
/// In the folder the containers share: for the server, for the database, and the database itself, to look at only.
const FOR_SERVER: &str = "server/settings.env";
const FOR_DATABASE: &str = "db/password";
const DATABASE: &str = "database";

const API_KEYS: &str = "PINLER_API_KEYS";
const WEB_SESSIONS: &str = "PINLER_WEB_SESSION_SECRET";
const CREDENTIALS: &str = "PINLER_CREDENTIALS_SECRET";
/// The one before. What it sealed opens with it alone, until it is sealed again.
const CREDENTIALS_BEFORE: &str = "PINLER_CREDENTIALS_SECRET_BEFORE";
const DATABASE_PASSWORD: &str = "PINLER_POSTGRES_PASSWORD";
/// The secrets that open what is saved.
const OPENING: [&str; 2] = [CREDENTIALS, DATABASE_PASSWORD];
const PUBLIC_URL: &str = "PINLER_PUBLIC_URL";
const WEB_PORT: &str = "PINLER_WEB_PORT";

/// The file in the folder of a Postgres database that says its release, and how deep it lies at most.
const POSTGRES_RELEASE: &str = "PG_VERSION";
const POSTGRES_DEPTH: usize = 3;

/// What a person hears when a line they lack is one the installation had.
const OF_BEFORE: &str = " They hold the secrets this installation works with.";

/// What happens to a secret in `.env` that is another one than the installation works with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangedSecrets {
    /// Nothing is written, and the person hears which one it is.
    Refuse,
    /// The person changed it on purpose.
    Accept,
}

/// Why the settings were not written.
#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    /// A file cannot be read or written.
    #[error("{path}: {reason}.")]
    File {
        /// The file.
        path: String,
        /// What the system says.
        reason: std::io::Error,
    },
    /// The settings file has a line that is none.
    #[error("{SETTINGS}: {0}.")]
    Line(WrongLine),
    /// The keys are written in another way.
    #[error("{SETTINGS}: {API_KEYS} is no JSON object that gives each workspace its key.")]
    Keys,
    /// Nothing random can be had.
    #[error("This computer gives no random bytes, so no secret can be made.")]
    NoRandomBytes,
    /// The settings file was written by hand and lacks what the containers need.
    #[error(
        "{SETTINGS} has no {}. Setup never changes a file that is there: add the lines in {TO_ADD} to it, then start \
         again.{of_before}",
        .names.join(", no ")
    )]
    Missing {
        /// The settings.
        names: Vec<&'static str>,
        /// A sentence more when the installation had them before.
        of_before: &'static str,
    },
    /// The settings file holds other secrets than the installation works with.
    #[error(
        "These settings in {SETTINGS} are gone or are not the ones this installation works with: {}. Nothing was \
         written over. Saved accounts and the database only open with the right ones. They stand in {TO_ADD}: put them \
         back into {SETTINGS}, then start again. Until then the server can stand still. If you changed them on purpose, \
         run this once: docker compose -f compose.server.yaml run --rm setup --accept-changed-secrets. If this folder is \
         for another installation, give that one a name of its own with COMPOSE_PROJECT_NAME in {SETTINGS}.",
        .0.join(", ")
    )]
    Changed(Vec<&'static str>),
    /// Neither the settings file nor its copy is there, and a database is.
    #[error(
        "There is a database of Pinler here, and no {SETTINGS} that belongs to it. New secrets would not open it, so \
         none were made. Put the {SETTINGS} of this installation into this folder, then start again. For a new \
         installation beside it, put COMPOSE_PROJECT_NAME with another name into the environment."
    )]
    DatabaseWithoutSettings,
    /// The database and the server would read different passwords.
    #[error("{SETTINGS}: {DATABASE_PASSWORD} may hold letters, digits and - _ . ~ only.")]
    Password,
    /// Compose puts something else into a value.
    #[error(
        "{SETTINGS}: the value of {} holds a $, and Compose puts a variable in its place. Put the value in single quotes.",
        .0.join(", ")
    )]
    Dollar(Vec<String>),
}

/// Writes what is missing in `folder`, and the copies for the containers that share `containers`. It gives back what the
/// person should know, one line each. No secret is in it.
pub fn set_up(
    folder: &Path,
    containers: Option<&Path>,
    changed: ChangedSecrets,
) -> Result<Vec<String>, SetupError> {
    let mut said = Vec::new();
    make_private(&folder.join(PRIVATE), folder)?;
    // The copy can be the last place that has the secrets, so it is read before anything is written.
    let copy = containers.map(|shared| read(&shared.join(FOR_SERVER)));
    let copy = copy.transpose()?.flatten();
    let file = folder.join(SETTINGS);
    let text = match (read(&file)?, &copy) {
        (Some(text), _) => text,
        (None, Some(kept)) => {
            said.push(format!(
                "{SETTINGS} was gone. It is back as this installation had it. Run the same command once more, so that \
                 Compose reads it too."
            ));
            write_new(&file, kept)?
        }
        (None, None) => {
            if containers.is_some_and(|shared| holds_database(&shared.join(DATABASE))) {
                return Err(SetupError::DatabaseWithoutSettings);
            }
            write_new(&file, &new_settings(containers.is_some())?)?
        }
    };
    let settings = EnvFile::parse(&text).map_err(SetupError::Line)?;
    let key = local_key(&settings)?;
    let copy = EnvFile::parse(&copy.unwrap_or_default()).unwrap_or_default();
    let to_add = folder.join(TO_ADD);
    if let Some(shared) = containers {
        check(&settings, &copy, changed, shared, &to_add)?;
    }
    if let Some(key) = key {
        write(&folder.join(KEY_FILE), &format!("{key}\n"), PRIVATE_FILE)?;
        said.push(format!("Local sign-in key file: {KEY_FILE}"));
    }
    said.push(format!("Configuration file: {SETTINGS}"));
    said.extend(address_beside_the_port(&settings));
    if let Some(shared) = containers {
        write(&shared.join(FOR_SERVER), &text, PRIVATE_FILE)?;
        let password = settings.get(DATABASE_PASSWORD).unwrap_or_default();
        write(&shared.join(FOR_DATABASE), &password, FOR_EVERYBODY)?;
        // Its lines are in the settings by now, and they are secret.
        remove(&to_add)?;
    }
    Ok(said)
}

/// Whether the containers can work with these settings, and whether they open what is there already.
fn check(
    settings: &EnvFile,
    copy: &EnvFile,
    changed: ChangedSecrets,
    shared: &Path,
    to_add: &Path,
) -> Result<(), SetupError> {
    let open: Vec<String> = settings.changed_by_compose().map(str::to_owned).collect();
    if !open.is_empty() {
        return Err(SetupError::Dollar(open));
    }
    let names = missing(settings);
    if !names.is_empty() {
        let is_lost = |name: &&str| OPENING.contains(name) && value_of(copy, name).is_none();
        if names.iter().any(is_lost) && holds_database(&shared.join(DATABASE)) {
            return Err(SetupError::DatabaseWithoutSettings);
        }
        let had_one = names.iter().any(|name| value_of(copy, name).is_some());
        let of_before = if had_one { OF_BEFORE } else { "" };
        let lines = names.iter().map(|name| {
            let kept = value_of(copy, name).map(|value| line(name, &value));
            kept.map_or_else(|| new_line(name), Ok)
        });
        let lines: Result<String, SetupError> = lines.collect();
        write(to_add, &lines?, PRIVATE_FILE)?;
        return Err(SetupError::Missing { names, of_before });
    }
    let is_plain = |one: char| one.is_ascii_alphanumeric() || "-_.~".contains(one);
    let password = settings.get(DATABASE_PASSWORD).unwrap_or_default();
    if !password.chars().all(is_plain) {
        return Err(SetupError::Password);
    }
    let others = others(settings, copy);
    if changed == ChangedSecrets::Refuse && !others.is_empty() {
        let lines = others.iter().filter_map(|name| {
            let value = value_of(copy, name)?;
            Some(line(name, &value))
        });
        write(to_add, &lines.collect::<String>(), PRIVATE_FILE)?;
        return Err(SetupError::Changed(others));
    }
    Ok(())
}

/// The settings to put back when `settings` would lose a secret that opens what is there. The copy is the last place
/// that has it.
fn others(settings: &EnvFile, copy: &EnvFile) -> Vec<&'static str> {
    let mut others = Vec::new();
    // Whoever changes the key of the accounts names the one before. Each of the two may stand in either place, as long as
    // both are there: accounts that were not sealed again since still need the older one.
    for secrets in [&[CREDENTIALS, CREDENTIALS_BEFORE][..], &[DATABASE_PASSWORD]] {
        let now: Vec<String> = secrets
            .iter()
            .filter_map(|name| value_of(settings, name))
            .collect();
        let kept = |name: &str| value_of(copy, name);
        if secrets
            .iter()
            .filter_map(|name| kept(name))
            .any(|value| !now.contains(&value))
        {
            let differs =
                |name: &&str| kept(name).is_some() && kept(name) != value_of(settings, name);
            others.extend(secrets.iter().copied().filter(differs));
        }
    }
    others
}

/// What a person should know whose browser finds the app at another address than the settings name. A server that
/// stands before Pinler can want just that, so it is no error.
fn address_beside_the_port(settings: &EnvFile) -> Option<String> {
    let address = Url::parse(&value_of(settings, PUBLIC_URL)?).ok()?;
    let is_here = matches!(
        address.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]")
    );
    let named = address.port_or_known_default()?.to_string();
    let port = value_of(settings, WEB_PORT).unwrap_or_else(|| "4311".to_owned());
    (is_here && named != port).then(|| {
        format!(
            "{PUBLIC_URL} in {SETTINGS} names the port {named}, and the app is at {port}. People can sign in only at the \
             address in {PUBLIC_URL}."
        )
    })
}

/// A setting that is empty counts as not set.
fn value_of(settings: &EnvFile, name: &str) -> Option<String> {
    let value = settings.get(name)?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Whether a folder has the data of a Postgres database. The image keeps it some folders deeper, one for each release.
fn holds_database(folder: &Path) -> bool {
    holds_file(folder, POSTGRES_RELEASE, POSTGRES_DEPTH)
}

fn holds_file(folder: &Path, name: &str, depth: usize) -> bool {
    if folder.join(name).is_file() {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    let mut folders = entries.filter_map(|entry| Some(entry.ok()?.path()));
    depth > 0 && folders.any(|path| path.is_dir() && holds_file(&path, name, depth - 1))
}

/// The settings of an installation that has none. In Compose the address follows the port, so it is not among them.
fn new_settings(in_compose: bool) -> Result<String, SetupError> {
    let secrets = [API_KEYS, WEB_SESSIONS, CREDENTIALS, DATABASE_PASSWORD].map(new_line);
    let mut text = String::new();
    for line in secrets {
        text += &line?;
    }
    if !in_compose {
        text += &line(PUBLIC_URL, "http://localhost:4311");
    }
    Ok(text)
}

/// A line that sets a secret nobody had before.
fn new_line(name: &str) -> Result<String, SetupError> {
    let secret = random_text::<32>().map_err(|_| SetupError::NoRandomBytes)?;
    if name == API_KEYS {
        return Ok(line(name, &json!({ "local": secret }).to_string()));
    }
    Ok(line(name, &secret))
}

/// A line that means the same to Compose and to the server.
fn line(name: &str, value: &str) -> String {
    let is_plain = |one: char| one.is_ascii_alphanumeric() || "-_.~+/=:".contains(one);
    if value.chars().all(is_plain) {
        format!("{name}={value}\n")
    } else {
        format!("{name}='{value}'\n")
    }
}

/// The key of the workspace `local`, when the settings have one.
fn local_key(settings: &EnvFile) -> Result<Option<String>, SetupError> {
    let Some(keys) = settings
        .get(API_KEYS)
        .filter(|keys| !keys.trim().is_empty())
    else {
        return Ok(None);
    };
    let keys: Value = serde_json::from_str(&keys).map_err(|_| SetupError::Keys)?;
    let keys = keys.as_object().ok_or(SetupError::Keys)?;
    Ok(keys.get("local").and_then(Value::as_str).map(str::to_owned))
}

/// What the containers cannot start without. Where people have accounts, or everybody looks at a demo, nobody needs a
/// key of the operator.
fn missing(settings: &EnvFile) -> Vec<&'static str> {
    let has_accounts = value_of(settings, "PINLER_AUTH_SECRET").is_some();
    let is_demo = value_of(settings, "PINLER_DEMO").is_some_and(|value| value == "true");
    let mut needed = vec![WEB_SESSIONS, CREDENTIALS, DATABASE_PASSWORD];
    if !has_accounts && !is_demo {
        needed.insert(0, API_KEYS);
    }
    needed.retain(|name| value_of(settings, name).is_none());
    needed
}

/// For the owner alone, and for every user of the container it is made for.
const PRIVATE_FILE: u32 = 0o600;
const FOR_EVERYBODY: u32 = 0o444;

fn read(path: &Path) -> Result<Option<String>, SetupError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(failed(path)(error)),
    }
}

/// Writes a file that is not there yet, and gives back what stands in it. When another setup was faster, that is its text.
fn write_new(path: &Path, text: &str) -> Result<String, SetupError> {
    let written = write_beside(path, text, PRIVATE_FILE)?;
    // A link never replaces a file. Some shared folders know no links, and there the file is moved.
    let done = match std::fs::hard_link(&written, path) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists && !path.exists() => {
            return std::fs::rename(&written, path)
                .map_err(failed(path))
                .map(|()| text.to_owned());
        }
        _ => read(path)?.unwrap_or_default(),
    };
    remove(&written)?;
    Ok(done)
}

fn remove(path: &Path) -> Result<(), SetupError> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(path)(error)),
        _ => Ok(()),
    }
}

/// Writes a file beside its place and moves it there, so nobody reads half of it.
fn write(path: &Path, text: &str, mode: u32) -> Result<(), SetupError> {
    let written = write_beside(path, text, mode)?;
    std::fs::rename(&written, path).map_err(failed(path))
}

/// The file, whole, under a name no other setup uses. It belongs to whom its folder belongs.
fn write_beside(path: &Path, text: &str, mode: u32) -> Result<PathBuf, SetupError> {
    let mut written = path.as_os_str().to_owned();
    let own = random_text::<8>().map_err(|_| SetupError::NoRandomBytes)?;
    written.push(format!(".{own}.part"));
    let written = PathBuf::from(written);
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Only its owner reads it while it is written.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, PRIVATE_FILE);
    let done = options.open(&written).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    done.map_err(failed(&written))?;
    set_mode(&written, mode)?;
    let folder = path.parent().unwrap_or(path);
    give_to_owner_of(folder, &written)?;
    Ok(written)
}

/// A folder only its owner opens.
fn make_private(path: &Path, like: &Path) -> Result<(), SetupError> {
    match std::fs::create_dir(path) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(()),
        Err(error) => return Err(failed(path)(error)),
    }
    set_mode(path, 0o700)?;
    give_to_owner_of(like, path)
}

fn failed(path: &Path) -> impl Fn(std::io::Error) -> SetupError {
    let path = path.display().to_string();
    move |reason| SetupError::File {
        path: path.clone(),
        reason,
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), SetupError> {
    use std::os::unix::fs::PermissionsExt as _;
    let permissions = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(path, permissions).map_err(failed(path))
}

/// In a container this runs as root, and what it writes in the folder of a person must be theirs.
#[cfg(unix)]
fn give_to_owner_of(folder: &Path, path: &Path) -> Result<(), SetupError> {
    use std::os::unix::fs::{MetadataExt as _, chown};
    let owner = std::fs::metadata(folder).map_err(failed(folder))?;
    let now = std::fs::metadata(path).map_err(failed(path))?;
    if (owner.uid(), owner.gid()) == (now.uid(), now.gid()) {
        return Ok(());
    }
    chown(path, Some(owner.uid()), Some(owner.gid())).map_err(failed(path))
}

#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "on Windows the folder of the person sees to who reads what"
)]
const fn set_mode(_: &Path, _: u32) -> Result<(), SetupError> {
    Ok(())
}

#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "on Windows a new file belongs to whoever runs the program"
)]
const fn give_to_owner_of(_: &Path, _: &Path) -> Result<(), SetupError> {
    Ok(())
}
