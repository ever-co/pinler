// SPDX-License-Identifier: Apache-2.0
//! The destinations of the installation: those of the catalog the setting `PINLER_CATALOG` names, then the files of the
//! operator, read once and kept.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use ever_pinler_catalog_api::read_bundle;
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::problem::Problem;
use ever_pinler_destination_api::Playbook;
use ever_pinler_destinations::{
    Catalogue, LoadError, Source, in_load_order, is_playbook_file, operator_files,
};
use ever_pinler_module_api::ModuleContext;

/// The catalog: a bundle or the folder of a catalog repository. Its destinations are the shipped ones.
pub(crate) const CATALOG: &str = "PINLER_CATALOG";
/// More playbook files of the operator, absolute paths separated by commas.
pub(crate) const DESTINATION_FILES: &str = "PINLER_DESTINATION_FILES";
/// The folder of a catalog that holds the destinations.
const FOLDER: &str = "destinations";
/// The deepest a file lies below that folder.
const DEEPEST: usize = 4;

/// The settings, for the manifest.
pub(crate) fn settings() -> Vec<EnvVar> {
    vec![
        EnvVar::optional(
            CATALOG,
            "The catalog: a bundle (`.json.zst`) or the folder of a catalog repository. Its destinations are the places a product can be listed.",
        ),
        EnvVar::optional(
            DESTINATION_FILES,
            "More destination playbooks of the operator: absolute paths of JSON files, separated by commas. An id may be defined once.",
        ),
        EnvVar::optional(
            ever_pinler_destinations::methods::REGISTRY_URL,
            "The registry of MCP servers that preparing an entry reads, when it is not the official one.",
        ),
        EnvVar::optional(
            crate::schedule::CHECK_HOURS,
            "How often each sent entry is read, in hours, 6 by default.",
        ),
        EnvVar::optional(
            crate::sending::SENDS_PER_DAY,
            "How many new entries one GitHub account opens in 24 hours, 1 by default.",
        ),
    ]
}

type Loaded = Result<Arc<Catalogue>, String>;

static READ: LazyLock<Mutex<BTreeMap<(String, String), Loaded>>> = LazyLock::new(Mutex::default);

/// The destinations, read on the first call. A file that breaks a rule leaves the installation without destinations
/// and every operation that needs one names the file.
pub(crate) fn destinations(cx: &ModuleContext) -> Result<Arc<Catalogue>, Problem> {
    let place = cx.env().get(CATALOG).unwrap_or_default().to_owned();
    let extra = cx
        .env()
        .get(DESTINATION_FILES)
        .unwrap_or_default()
        .to_owned();
    loaded(place, extra).map_err(|why| {
        let sentence = format!("The destinations cannot be read. {why}");
        Problem::unavailable("destinations_unreadable", sentence)
    })
}

fn loaded(place: String, extra: String) -> Loaded {
    let key = (place, extra);
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = read.get(&key) {
        return found.clone();
    }
    let catalogue = load(&key.0, &key.1).map_err(|error| error.to_string());
    if let Err(why) = &catalogue {
        tracing::error!(%why, "the destinations cannot be read");
    }
    let loaded = catalogue.map(Arc::new);
    read.insert(key, loaded.clone());
    loaded
}

/// Why the catalog or a file of the operator cannot be read.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadError {
    #[error(transparent)]
    Rules(#[from] LoadError),
    #[error("{0}")]
    File(String),
}

pub(crate) fn load(place: &str, extra: &str) -> Result<Catalogue, ReadError> {
    let mut sources = shipped(place)?;
    for path in operator_files(extra)? {
        let text = fs::read_to_string(&path)
            .map_err(|error| ReadError::File(format!("{path}: {error}")))?;
        sources.push(Source::text(path, &text));
    }
    Ok(Catalogue::load(sources)?)
}

fn shipped(place: &str) -> Result<Vec<Source>, ReadError> {
    if place.is_empty() {
        return Ok(Vec::new());
    }
    let path = Path::new(place);
    if path.is_dir() {
        return Ok(folder(&path.join(FOLDER)));
    }
    let packed = fs::read(path).map_err(|error| ReadError::File(format!("{place}: {error}")))?;
    let bundle = read_bundle(&packed).map_err(|error| ReadError::File(error.to_string()))?;
    let destinations = bundle.catalog.destinations.into_values();
    let sources = destinations.map(|destination| {
        let place = format!("{FOLDER}/{}", destination.id);
        let value = serde_json::to_value(destination).unwrap_or_default();
        Source::value(place, value)
    });
    Ok(sources.collect())
}

/// The playbooks of a folder, in the order they load in.
fn folder(root: &Path) -> Vec<Source> {
    let mut files = BTreeMap::new();
    add_files(root, root, 0, &mut files);
    let mut paths: Vec<String> = files.keys().cloned().collect();
    in_load_order(&mut paths);
    let sources = paths.into_iter().filter_map(|path| {
        let text = files.remove(&path)?;
        Some(Source::text(format!("{FOLDER}/{path}"), &text))
    });
    sources.collect()
}

fn add_files(root: &Path, place: &Path, depth: usize, files: &mut BTreeMap<String, String>) {
    let Ok(entries) = fs::read_dir(place) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && depth < DEEPEST {
            add_files(root, &path, depth + 1, files);
            continue;
        }
        let Ok(name) = path.strip_prefix(root) else {
            continue;
        };
        let name = name.to_string_lossy().replace('\\', "/");
        if !is_playbook_file(&name) {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&path) {
            files.insert(name, text);
        }
    }
}

/// The playbook with this id, or the refusal of the old app.
pub(crate) fn playbook(catalogue: &Catalogue, id: &str) -> Result<Playbook, Problem> {
    let found = catalogue.get(id).cloned();
    found.ok_or_else(crate::refusals::no_destination)
}

#[cfg(test)]
pub(crate) mod golden {
    use std::sync::{Arc, LazyLock, PoisonError};

    use ever_pinler_destinations::{Catalogue, Source};
    use ever_pinler_golden_cases::legacy_destinations;

    use super::READ;

    pub(crate) static SHIPPED: LazyLock<Arc<Catalogue>> = LazyLock::new(|| {
        let sources = legacy_destinations(Source::value).expect("the recorded destinations");
        Arc::new(Catalogue::load(sources).expect("valid playbooks"))
    });

    /// Give the demo its recorded candidates under a cache key used only by this test.
    pub(crate) fn for_demo() -> String {
        let place = "test:recorded-demo-destinations".to_owned();
        let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
        read.insert((place.clone(), String::new()), Ok(Arc::clone(&SHIPPED)));
        place
    }
}
