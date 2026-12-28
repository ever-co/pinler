// SPDX-License-Identifier: Apache-2.0
//! The playbooks an installation works with: those of the catalog, then the files of the operator, each id once and
//! every requirement known.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ever_pinler_destination_api::Playbook;
use serde_json::Value;

use crate::check::{Issue, read_playbook};

/// Why the playbooks cannot be used. The server does not start with one.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    /// A file breaks the rules of a playbook.
    #[error("Invalid destination playbook {place}: {detail}")]
    Invalid {
        /// The file.
        place: String,
        /// What is wrong, each with its field.
        detail: String,
    },
    /// Two files define one id.
    #[error("Duplicate destination ID: {0}")]
    Duplicate(String),
    /// A playbook requires a destination nobody defines.
    #[error("Destination {id} requires an unknown destination: {missing}")]
    UnknownRequirement {
        /// The playbook.
        id: String,
        /// What it requires.
        missing: String,
    },
    /// The setting names a file by a relative path.
    #[error("Destination files require absolute paths.")]
    RelativePath,
}

/// A playbook file, read as JSON or not.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// Where it comes from, as an error names it.
    pub place: String,
    /// Its content, or why it is no JSON.
    pub json: Result<Value, String>,
}

impl Source {
    /// A file with its text.
    #[must_use]
    pub fn text(place: impl Into<String>, text: &str) -> Self {
        let json = serde_json::from_str(text).map_err(|error| error.to_string());
        Self {
            place: place.into(),
            json,
        }
    }

    /// A value that was read already.
    #[must_use]
    pub fn value(place: impl Into<String>, json: Value) -> Self {
        Self {
            place: place.into(),
            json: Ok(json),
        }
    }
}

/// The playbooks in their order: the catalog's by path, then the operator's in the order given. The order decides ties.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalogue {
    playbooks: Vec<Playbook>,
    by_id: BTreeMap<String, usize>,
}

impl Catalogue {
    /// Reads every file, then checks the ids and requirements across them.
    ///
    /// # Errors
    ///
    /// The first file that breaks a rule, else the first id twice, else the first unknown requirement.
    pub fn load(sources: Vec<Source>) -> Result<Self, LoadError> {
        let mut playbooks = Vec::new();
        for source in sources {
            playbooks.push(read(&source)?);
        }
        let mut ids = BTreeSet::new();
        for playbook in &playbooks {
            if !ids.insert(playbook.id.clone()) {
                return Err(LoadError::Duplicate(playbook.id.clone()));
            }
        }
        for playbook in &playbooks {
            let missing = playbook
                .requires
                .iter()
                .find(|requirement| !ids.contains(&requirement.destination));
            if let Some(missing) = missing {
                return Err(LoadError::UnknownRequirement {
                    id: playbook.id.clone(),
                    missing: missing.destination.clone(),
                });
            }
        }
        let by_id = playbooks
            .iter()
            .enumerate()
            .map(|(index, playbook)| (playbook.id.clone(), index))
            .collect();
        Ok(Self { playbooks, by_id })
    }

    /// Every playbook, in order.
    #[must_use]
    pub fn all(&self) -> &[Playbook] {
        &self.playbooks
    }

    /// The playbook with this id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Playbook> {
        let index = self.by_id.get(id)?;
        self.playbooks.get(*index)
    }

    /// How many there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.playbooks.len()
    }

    /// There is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.playbooks.is_empty()
    }
}

fn read(source: &Source) -> Result<Playbook, LoadError> {
    let invalid = |detail: String| LoadError::Invalid {
        place: source.place.clone(),
        detail,
    };
    let json = source.json.clone().map_err(invalid)?;
    read_playbook(&json).map_err(|issues| {
        let lines: Vec<String> = issues.iter().map(Issue::line).collect();
        invalid(lines.join("; "))
    })
}

/// A file of a folder of playbooks: its name ends in `.json`, in small letters.
#[must_use]
pub fn is_playbook_file(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| extension == "json")
}

/// Puts the paths of a folder in the order the playbooks load in, which decides ties later: by their code units, as the
/// old language sorts.
pub fn in_load_order(paths: &mut [String]) {
    paths.sort_by(|one, other| one.encode_utf16().cmp(other.encode_utf16()));
}

/// The files the setting `PINLER_DESTINATION_FILES` names: absolute paths separated by commas, blanks left out.
///
/// # Errors
///
/// When one path is not absolute.
pub fn operator_files(setting: &str) -> Result<Vec<String>, LoadError> {
    let paths = setting
        .split(',')
        .map(ever_pinler_text_rules::characters::trim)
        .filter(|one| !one.is_empty());
    let paths: Vec<String> = paths.map(str::to_owned).collect();
    let relative = paths.iter().any(|path| !is_absolute(path));
    if relative {
        return Err(LoadError::RelativePath);
    }
    Ok(paths)
}

/// Absolute on this system or on the other one, so a setting reads the same on Windows and Linux.
fn is_absolute(path: &str) -> bool {
    Path::new(path).is_absolute() || path.starts_with('/')
}
