// SPDX-License-Identifier: Apache-2.0
//! The channels outside of Pinler the operator lists, and the workspaces that may use each, read from the two variables
//! the old server read at its start.
//!
//! An entry of the list names a channel the way the old server loaded it: by the path of its module in the image or in
//! a checkout (`/srv/packages/plugins/alert-email/index.mjs`), or by its package name (`@ever-pinler/alert-sink-email`).
//! Here it selects the compiled plugin with that channel id, so an operator changes nothing. Any other entry is a module
//! of the operator's own, which this server cannot run yet, and stops the start with its name.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::env::{DeclaredEnv, EnvVar};
use ever_pinler_core::principal::Workspace;

use crate::channels::INBOX;

/// The channels, in their order.
pub(crate) const MODULES: &str = "PINLER_ALERT_SINK_MODULES";
/// The channel ids each workspace may use.
pub(crate) const GRANTS: &str = "PINLER_ALERT_SINK_GRANTS";

/// The sentence of the old server for a channel that cannot be told apart from another.
const INVALID_SINK: &str = "Invalid or duplicate research alert sink.";
/// The sentence of the old server for grants that are no map of lists.
const INVALID_GRANTS: &str = "Invalid tenant research alert sink grants.";

/// The package name of a channel module, before the name of its channel.
const PACKAGE: &str = "@ever-pinler/alert-sink-";
/// The folders of a channel module, in the image and in a checkout.
const FOLDERS: [&str; 2] = ["packages", "plugins"];
/// The file of a channel module.
const ENTRY_FILE: &str = "index.mjs";
/// The longest channel id.
const LONGEST_ID: usize = 64;

/// The two variables.
pub(crate) fn variables() -> Vec<EnvVar> {
    vec![
        EnvVar::optional(
            MODULES,
            "The alert channels outside of Pinler, comma-separated and in their order, by the path or the package name of \
             their module.",
        ),
        EnvVar::optional(
            GRANTS,
            "The alert channels each workspace may use: a JSON map from the name of a workspace, or its id, to a list of channel ids.",
        ),
    ]
}

/// What the operator set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    /// The ids of the channels, in the order of the list.
    pub(crate) listed: Vec<String>,
    /// The channel ids each workspace may use, by the name of the workspace or its id.
    pub(crate) grants: BTreeMap<String, BTreeSet<String>>,
}

impl Settings {
    /// The settings in these values, or every sentence that stops the start.
    pub(crate) fn of(env: &DeclaredEnv) -> Result<Self, Vec<String>> {
        let listed = listed(env.get(MODULES).unwrap_or_default());
        let grants = grants(env.get(GRANTS).unwrap_or_default());
        match (listed, grants) {
            (Ok(listed), Ok(grants)) => Ok(Self { listed, grants }),
            (listed, grants) => Err(listed.err().into_iter().chain(grants.err()).collect()),
        }
    }

    /// Whether no workspace may use any channel outside of Pinler.
    pub(crate) fn grants_nothing(&self) -> bool {
        self.listed.is_empty() || self.grants.is_empty()
    }

    /// The channels of the list this workspace may use, in the order of the list. The operator grants them to a workspace
    /// by its name, as before, or by its id. Nobody picks the name of a workspace but the operator, so no one gets a
    /// grant by calling theirs the same.
    pub(crate) fn granted(&self, workspace: &Workspace) -> Vec<&str> {
        let keys = [workspace.name.to_string(), workspace.id.uuid().to_string()];
        let sets: Vec<_> = keys.iter().filter_map(|key| self.grants.get(key)).collect();
        let listed = self.listed.iter().map(String::as_str);
        listed
            .filter(|id| sets.iter().any(|granted| granted.contains(*id)))
            .collect()
    }
}

/// The ids the entries of the list name, in their order. Entries are trimmed, and empty ones are skipped.
fn listed(value: &str) -> Result<Vec<String>, String> {
    let mut ids: Vec<String> = Vec::new();
    for entry in value.split(',').map(str::trim) {
        if entry.is_empty() {
            continue;
        }
        let Some(id) = channel_of(entry) else {
            return Err(format!(
                "{MODULES} names {entry}, a channel module of the operator's own, which this server cannot run yet."
            ));
        };
        if !is_id(&id) || id == INBOX || ids.contains(&id) {
            return Err(INVALID_SINK.to_owned());
        }
        ids.push(id);
    }
    Ok(ids)
}

/// The channel id an entry names, or None for a module of the operator's own. The file channel kept the id it had.
fn channel_of(entry: &str) -> Option<String> {
    let name = match entry.strip_prefix(PACKAGE) {
        Some(name) => name.to_owned(),
        None => folder_of(entry)?,
    };
    let id = if name == "file" { "local-file" } else { &name };
    Some(id.to_owned())
}

/// The channel of `…/packages/plugins/alert-<channel>/index.mjs`, with either kind of slash.
fn folder_of(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let mut parts = path.rsplit('/');
    if parts.next()? != ENTRY_FILE {
        return None;
    }
    let folder = parts.next()?;
    let mut above = parts.take(FOLDERS.len()).collect::<Vec<_>>();
    above.reverse();
    if above != FOLDERS {
        return None;
    }
    folder.strip_prefix("alert-").map(str::to_owned)
}

/// Whether a channel id has the shape of one: a small letter, then up to 63 small letters, digits and hyphens.
fn is_id(id: &str) -> bool {
    let mut characters = id.chars();
    let starts = characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase());
    let rest = characters.all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one == '-');
    starts && rest && id.len() <= LONGEST_ID
}

/// The grants: a map from the name or the id of a workspace to the channel ids it may use. Nothing set grants nothing.
fn grants(value: &str) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    if value.trim().is_empty() {
        return Ok(BTreeMap::new());
    }
    let read = serde_json::from_str::<BTreeMap<String, Vec<String>>>(value);
    let read = read.map_err(|_| INVALID_GRANTS.to_owned())?;
    let sets = read
        .into_iter()
        .map(|(workspace, ids)| (workspace, ids.into_iter().collect()));
    Ok(sets.collect())
}

#[cfg(test)]
mod tests;
