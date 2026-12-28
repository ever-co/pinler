// SPDX-License-Identifier: Apache-2.0
//! The files an operator keeps settings in, beside the environment.

use std::path::PathBuf;

use ever_pinler_core::env::{ProcessEnv, Source};
use ever_pinler_core::env_file::{EnvFile, WrongLine};

/// Names a file with settings, one `NAME=value` a line. The environment wins over it.
const SETTINGS_FILE: &str = "PINLER_SETTINGS_FILE";
/// Names a second file with settings, such as the keys of suppliers. The first file wins over it.
const PROVIDER_FILE: &str = "PINLER_PROVIDER_ENV_FILE";

/// A file of settings that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum SettingsFileError {
    /// It cannot be opened.
    #[error("{name} names {path}, which cannot be read: {reason}.")]
    Unreadable {
        /// The setting that names the file.
        name: &'static str,
        /// The file.
        path: String,
        /// What the system says.
        reason: std::io::Error,
    },
    /// A line of it is wrong.
    #[error("{name} names {path}: {line}.")]
    Wrong {
        /// The setting that names the file.
        name: &'static str,
        /// The file.
        path: String,
        /// Which line.
        line: WrongLine,
    },
}

/// Adds the settings of these files to the environment. A program does it before it reads anything.
pub fn read_settings_files() -> Result<(), SettingsFileError> {
    let files = files_of(&ProcessEnv)?;
    // Only a second call could be refused, and it would read the same files.
    let _ = ProcessEnv::add_files(files);
    Ok(())
}

/// The first file may name the second one.
fn files_of(env: &impl Source) -> Result<Vec<EnvFile>, SettingsFileError> {
    let mut files: Vec<EnvFile> = Vec::new();
    for name in [SETTINGS_FILE, PROVIDER_FILE] {
        let in_a_file = || files.iter().find_map(|file| file.get(name));
        let path = env.get(name).or_else(in_a_file).unwrap_or_default();
        let path = path.trim();
        if !path.is_empty() {
            files.push(read(name, PathBuf::from(path))?);
        }
    }
    Ok(files)
}

fn read(name: &'static str, file: PathBuf) -> Result<EnvFile, SettingsFileError> {
    let path = file.display().to_string();
    let text = std::fs::read_to_string(file);
    let text = text.map_err(|reason| SettingsFileError::Unreadable {
        name,
        path: path.clone(),
        reason,
    })?;
    EnvFile::parse(&text).map_err(|line| SettingsFileError::Wrong { name, path, line })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn place(name: &str) -> PathBuf {
        let place = std::env::temp_dir().join(format!("pinler-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&place).expect("a folder");
        place
    }

    fn named(name: &str, path: &std::path::Path) -> (String, String) {
        (name.to_owned(), path.display().to_string())
    }

    #[test]
    fn the_first_file_names_the_second_and_wins_over_it() {
        let place = place("settings-files");
        let (first, second) = (place.join("first"), place.join("second"));
        let names_it = format!("{PROVIDER_FILE}='{}'\nPINLER_A=first", second.display());
        std::fs::write(&first, names_it).expect("a file");
        std::fs::write(&second, "PINLER_A=second\nPINLER_B=second").expect("a file");
        let env = HashMap::from([named(SETTINGS_FILE, &first)]);
        let files = files_of(&env).expect("two files");
        let found = |name| files.iter().find_map(|file| file.get(name));
        assert_eq!(found("PINLER_A").as_deref(), Some("first"));
        assert_eq!(found("PINLER_B").as_deref(), Some("second"));

        let mut emptied = env;
        emptied.insert(PROVIDER_FILE.to_owned(), String::new());
        assert_eq!(files_of(&emptied).expect("one file").len(), 1);
        std::fs::remove_dir_all(place).expect("the folder of this test");
    }

    #[test]
    fn a_file_that_cannot_be_used_is_named_and_not_shown() {
        let place = place("settings-refused");
        let file = place.join("settings");
        let env = HashMap::from([named(SETTINGS_FILE, &file)]);
        let missing = files_of(&env).expect_err("no file").to_string();
        assert!(missing.starts_with(SETTINGS_FILE), "{missing}");
        std::fs::write(&file, "PINLER_A=x\nmade-up").expect("a file");
        let wrong = files_of(&env).expect_err("a wrong line").to_string();
        assert!(wrong.ends_with("line 2 is no NAME=value."), "{wrong}");
        assert!(!wrong.contains("made-up"), "{wrong}");
        assert_eq!(files_of(&HashMap::new()).expect("no file").len(), 0);
        std::fs::remove_dir_all(place).expect("the folder of this test");
    }
}
