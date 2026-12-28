// SPDX-License-Identifier: Apache-2.0
//! Where the program keeps its files on each system.

use std::path::{Path, PathBuf};

use ever_pinler_core::env::{Env, ProcessEnv, Source};

use super::failure::{Failure, Outcome};

const FOLDER: &str = "pinler";

/// The folders of this person.
#[derive(Debug, Clone)]
pub(crate) struct Places {
    /// Settings, and keys where there is no keychain.
    pub(crate) config: PathBuf,
    /// Copies that can be made again.
    pub(crate) cache: PathBuf,
    /// The home folder, where agents keep their settings.
    pub(crate) home: PathBuf,
}

impl Places {
    /// The folders, from the environment of the process.
    pub(crate) fn find() -> Outcome<Self> {
        Self::of(&ProcessEnv, std::env::home_dir())
    }

    fn of(source: &(impl Source + Copy), home: Option<PathBuf>) -> Outcome<Self> {
        let env = Env::from_source(*source);
        let named = |name| env.optional(name).ok().flatten().map(PathBuf::from);
        let Some(home) = home else {
            return Err(Failure::local("Your home folder was not found.")
                .next("Name a folder for the settings in PINLER_CONFIG_DIR."));
        };
        let standard = Standard::of(source, &home);
        let config = named("PINLER_CONFIG_DIR").unwrap_or(standard.config);
        let cache = named("PINLER_CACHE_DIR").unwrap_or(standard.cache);
        Ok(Self {
            config,
            cache,
            home,
        })
    }
}

struct Standard {
    config: PathBuf,
    cache: PathBuf,
}

impl Standard {
    /// `AppData` on Windows, `Library` on macOS, the XDG folders elsewhere.
    fn of(source: &impl Source, home: &Path) -> Self {
        let folder = |name: &str, otherwise: PathBuf| {
            let named = source.get(name).filter(|value| !value.trim().is_empty());
            named.map_or(otherwise, PathBuf::from)
        };
        if cfg!(windows) {
            let local = folder("LOCALAPPDATA", home.join("AppData").join("Local"));
            return Self {
                config: folder("APPDATA", home.join("AppData").join("Roaming")).join(FOLDER),
                cache: local.join(FOLDER).join("cache"),
            };
        }
        if cfg!(target_os = "macos") {
            let library = home.join("Library");
            return Self {
                config: library.join("Application Support").join(FOLDER),
                cache: library.join("Caches").join(FOLDER),
            };
        }
        Self {
            config: folder("XDG_CONFIG_HOME", home.join(".config")).join(FOLDER),
            cache: folder("XDG_CACHE_HOME", home.join(".cache")).join(FOLDER),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct Named(&'static [(&'static str, &'static str)]);

    impl Source for Named {
        fn get(&self, name: &str) -> Option<String> {
            let found = self.0.iter().find(|(known, _)| *known == name);
            found.map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn a_named_folder_wins() {
        let named = Named(&[
            ("PINLER_CONFIG_DIR", "settings-here"),
            ("PINLER_CACHE_DIR", "copies-here"),
        ]);
        let places = Places::of(&named, Some(PathBuf::from("home"))).expect("the folders");
        assert_eq!(places.config, PathBuf::from("settings-here"));
        assert_eq!(places.cache, PathBuf::from("copies-here"));
    }

    #[test]
    fn without_a_name_the_folder_of_the_system_is_used() {
        let places = Places::of(&Named(&[]), Some(PathBuf::from("home"))).expect("the folders");
        assert!(places.config.starts_with("home"));
        assert!(places.config.ends_with(FOLDER));
        assert!(places.cache.starts_with("home"));
    }

    #[test]
    fn without_a_home_the_person_hears_what_to_set() {
        let failure = Places::of(&Named(&[]), None).expect_err("no folder");
        assert!(failure.next[0].contains("PINLER_CONFIG_DIR"));
    }
}
