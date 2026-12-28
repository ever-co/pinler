// SPDX-License-Identifier: Apache-2.0
//! The catalog this installation works with, read once per process from the bundle or the folder the setting names, and
//! for a workspace that describes services itself, that catalog with its services added.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use ever_pinler_catalog_api::{Catalog, Problem, Runs, read_bundle, read_files};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use ever_pinler_module_api::ModuleContext;

use crate::own;
use crate::search::Index;

/// The setting that names the catalog.
pub(crate) const CATALOG: &str = "PINLER_CATALOG";
/// The folder of the checked copy of the catalog, in the working folder of the server.
const KEPT_COPY: &str = "catalog";
/// The bundle in that folder.
const KEPT_BUNDLE: &str = "pinler-catalog.json.zst";
/// The folders of a catalog the toolbox reads. Destinations belong to submissions.
const FOLDERS: [&str; 5] = ["jobs", "providers", "examples", "recipes", "skills"];
/// The deepest a file of a catalog lies below its folder.
const DEEPEST: usize = 4;

/// The setting, for the manifest.
pub(crate) fn setting() -> EnvVar {
    EnvVar::optional(
        CATALOG,
        "The catalog of tools: a bundle (`.json.zst`), a folder that holds the checked copy `pinler-catalog.json.zst`, or the folder of a catalog repository. Without it, `catalog/` in the working folder of the server, where the repository keeps its checked copy.",
    )
    .or(KEPT_COPY)
}

/// A catalog and its index.
#[derive(Debug, Default)]
pub(crate) struct Library {
    /// The files.
    pub(crate) catalog: Catalog,
    /// The words of its jobs and tools.
    pub(crate) index: Index,
}

static READ: LazyLock<Mutex<BTreeMap<String, Arc<Library>>>> = LazyLock::new(Mutex::default);
/// The libraries of workspaces with services of their own, by the catalog and the versions of their files.
static JOINED: LazyLock<Mutex<BTreeMap<String, Arc<Library>>>> = LazyLock::new(Mutex::default);
/// The most joined libraries kept at once; past it they are built again.
const MOST_JOINED: usize = 256;

impl Library {
    /// The library of the catalog the setting names, read on the first call.
    pub(crate) fn of(cx: &ModuleContext) -> Arc<Self> {
        let place = cx.env().get(CATALOG).unwrap_or_default().to_owned();
        let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(library) = read.get(&place) {
            return Arc::clone(library);
        }
        let library = Arc::new(Self::new(read_catalog(&place)));
        read.insert(place, Arc::clone(&library));
        library
    }

    /// The library of a workspace: the catalog, with the services the workspace describes itself.
    pub(crate) async fn for_scope(
        cx: &ModuleContext,
        scope: &TenantScope,
    ) -> Result<Arc<Self>, DbErr> {
        let shared = Self::of(cx);
        let txn = cx.txn(scope).await?;
        let services = own::all(&txn).await?;
        txn.rollback().await?;
        if services.is_empty() {
            return Ok(shared);
        }
        let place = cx.env().get(CATALOG).unwrap_or_default();
        let versions = services
            .iter()
            .map(|service| format!("{}@{}", service.service, service.changed_at));
        let versions: Vec<String> = versions.collect();
        let key = format!(
            "{place}|{}|{}",
            scope.workspace().uuid(),
            versions.join(",")
        );
        if let Some(library) = JOINED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            return Ok(Arc::clone(library));
        }
        let library = Arc::new(Self::new(own::joined(&shared.catalog, &services)));
        let mut joined = JOINED.lock().unwrap_or_else(PoisonError::into_inner);
        if joined.len() >= MOST_JOINED {
            joined.clear();
        }
        joined.insert(key, Arc::clone(&library));
        Ok(library)
    }

    /// A library of these files.
    pub(crate) fn new(catalog: Catalog) -> Self {
        let index = Index::of(&catalog);
        Self { catalog, index }
    }
}

/// A tool server is always a workspace's own, so its whole answer is the workspace's and comes back as the result: the
/// tools of tool servers in the shared catalog are left out.
fn without_tool_servers(mut catalog: Catalog) -> Catalog {
    let before = catalog.tools.len();
    catalog.tools.retain(|_, tool| tool.runs != Runs::Mcp);
    let left = before - catalog.tools.len();
    if left > 0 {
        tracing::warn!(
            left,
            "tools of tool servers in the shared catalog were left out"
        );
    }
    catalog
}

pub(crate) fn read_catalog(place: &str) -> Catalog {
    if place.is_empty() {
        return Catalog::default();
    }
    let path = Path::new(place);
    let kept = path.join(KEPT_BUNDLE);
    let read = if kept.is_file() {
        read_packed(&kept)
    } else if path.is_dir() {
        Ok(read_folder(path))
    } else {
        read_packed(path)
    };
    match read {
        Ok((catalog, problems)) => {
            let catalog = without_tool_servers(catalog);
            if !problems.is_empty() {
                let first = problems
                    .first()
                    .map_or_else(String::new, ToString::to_string);
                tracing::warn!(
                    count = problems.len(),
                    first,
                    "entries of the catalog were left out"
                );
            }
            catalog
        }
        Err(why) => {
            tracing::warn!(
                why,
                "the catalog cannot be read, the toolbox starts without it"
            );
            Catalog::default()
        }
    }
}

fn read_packed(path: &Path) -> Result<(Catalog, Vec<Problem>), String> {
    let packed = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let bundle = read_bundle(&packed).map_err(|error| error.to_string())?;
    Ok((bundle.catalog, bundle.problems))
}

fn read_folder(root: &Path) -> (Catalog, Vec<Problem>) {
    let mut files = Vec::new();
    for folder in FOLDERS {
        add_files(root, &root.join(folder), 0, &mut files);
    }
    read_files(files)
}

fn add_files(root: &Path, place: &Path, depth: usize, files: &mut Vec<(String, String)>) {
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
        if let Ok(text) = fs::read_to_string(&path) {
            files.push((name, text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROVIDER: &str = "kind: provider
version: 1
id: zeta
title: Zeta
about: Made up for tests.
home: https://zeta.test
docs: https://zeta.test/docs
areas: [web]
origin: https://api.zeta.test
access: { way: none }
terms: { resale: unclear, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

    fn tool(name: &str, runs: &str, request: &str) -> String {
        format!(
            "kind: tool
version: 1
id: zeta.{name}
title: Read with Zeta
about: Made up for tests.
effect: read
runs: {runs}
input: {{ type: object, properties: {{ url: {{ type: string }} }} }}
request: {request}
answer: {{ form: json }}
price: {{ per: free, source: https://zeta.test/terms, checked: 2026-12-20 }}
checked: 2026-12-20
"
        )
    }

    #[test]
    fn the_checked_copy_is_read_from_its_folder() {
        let root = env!("CARGO_MANIFEST_DIR");
        let catalog = read_catalog(&format!("{root}/../../../{KEPT_COPY}"));
        assert!(catalog.tools.len() > 100, "{} tools", catalog.tools.len());
        assert!(!catalog.jobs.is_empty());
    }

    #[test]
    fn the_shared_catalog_holds_no_tool_of_a_tool_server() {
        let files = vec![
            (
                "providers/zeta/provider.yaml".to_owned(),
                PROVIDER.to_owned(),
            ),
            (
                "providers/zeta/tools/read.yaml".to_owned(),
                tool("read", "http", "{ method: GET, path: /read }"),
            ),
            (
                "providers/zeta/tools/ask.yaml".to_owned(),
                tool("ask", "mcp", "{ method: POST, path: /mcp, call: ask }"),
            ),
        ];
        let (catalog, problems) = read_files(files);
        assert_eq!(problems, Vec::<Problem>::new());
        assert_eq!(catalog.tools.len(), 2);
        let kept: Vec<String> = without_tool_servers(catalog).tools.into_keys().collect();
        assert_eq!(kept, ["zeta.read"]);
    }
}
