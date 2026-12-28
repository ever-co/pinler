// SPDX-License-Identifier: Apache-2.0
//! The files the tests read: the worked example of the catalog and three made-up services.
#![allow(
    dead_code,
    unreachable_pub,
    reason = "every test file uses a part of it"
)]

use std::fs;
use std::path::Path;

use ever_pinler_catalog_api::{Catalog, Problem, read_files};

/// The files of a folder of `crates/contracts/catalog/tests/files`, under their paths in the catalog.
pub fn folder(name: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../contracts/catalog/tests/files")
        .join(name);
    let mut files = Vec::new();
    add_files(&root, &root, &mut files);
    files.sort();
    files
}

fn add_files(root: &Path, place: &Path, files: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(place).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            add_files(root, &path, files);
            continue;
        }
        let name = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        files.push((name, fs::read_to_string(&path).unwrap()));
    }
}

/// A catalog that reads without a problem.
pub fn catalog(name: &str) -> Catalog {
    let (catalog, problems) = read_files(folder(name));
    assert_eq!(problems, Vec::<Problem>::new());
    catalog
}

/// The same files with one of them changed.
pub fn changed(name: &str, path: &str, change: impl Fn(&str) -> String) -> Catalog {
    let files = folder(name).into_iter().map(|(known, text)| {
        let text = if known == path { change(&text) } else { text };
        (known, text)
    });
    let (catalog, problems) = read_files(files);
    assert_eq!(problems, Vec::<Problem>::new());
    catalog
}
