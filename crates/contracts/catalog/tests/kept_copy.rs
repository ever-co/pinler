// SPDX-License-Identifier: Apache-2.0
//! The copy of the catalog this repository keeps reads whole and passes the checks of this version.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::fs;
use std::path::{Path, PathBuf};

use ever_pinler_catalog_api::{Problem, check, read_bundle};

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../catalog")
        .join(name)
}

#[test]
fn the_kept_copy_reads_whole_and_passes_the_checks() {
    let bundle = read_bundle(&fs::read(kept("pinler-catalog.json.zst")).unwrap()).unwrap();
    assert_eq!(bundle.problems, Vec::<Problem>::new());
    assert!(!bundle.catalog.tools.is_empty());
    assert!(!bundle.catalog.destinations.is_empty());
    assert_eq!(check(&bundle.catalog), Vec::<Problem>::new());
}

#[test]
fn the_kept_copy_is_the_version_its_lock_names() {
    let bundle = read_bundle(&fs::read(kept("pinler-catalog.json.zst")).unwrap()).unwrap();
    let lock: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(kept("lock.json")).unwrap()).unwrap();
    assert_eq!(bundle.catalog.version.as_deref(), lock["version"].as_str());
}
