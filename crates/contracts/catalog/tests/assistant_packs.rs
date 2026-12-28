// SPDX-License-Identifier: Apache-2.0
//! The files in `files/assistant-packs` are read here and by the check of the catalog repository, and both have to say what
//! `words.json` holds. The file with their form is the same there, `schema/assistant-pack.v1.json`.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ever_pinler_agents_api::{AssistantPack, LARGEST_PACK};
use ever_pinler_catalog_api::{Problem, check, read_assistant_pack, read_files};
use serde_json::Value;

const HOME: &str = "assistant-packs/shelf-check/pack.yaml";

fn place(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/files")
        .join(name)
}

/// The texts of a folder, by the names of the files without their ending.
fn texts(folder: &str) -> BTreeMap<String, String> {
    let entries = fs::read_dir(place("assistant-packs").join(folder)).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let texts = paths.map(|path| {
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        (name, fs::read_to_string(path).unwrap())
    });
    texts.collect()
}

fn line(problem: &Problem) -> String {
    match &problem.field {
        Some(field) => format!("{field}: {}", problem.message),
        None => problem.message.clone(),
    }
}

/// Everything that is said about a file: about its form, or else about what it says.
fn said(text: &str) -> Vec<String> {
    match read_assistant_pack(HOME, text) {
        Ok(pack) => {
            let problems = pack.problems().into_iter();
            let problems = problems.map(|one| Problem::at(HOME, &one.path, one.message));
            problems.map(|one| line(&one)).collect()
        }
        Err(problem) => vec![line(&problem)],
    }
}

#[test]
fn the_good_files_are_read_without_a_word() {
    let files = texts("good");
    assert!(files.len() >= 12, "{}", files.len());
    for (name, text) in files {
        assert_eq!(said(&text), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn each_bad_file_is_refused_in_the_shared_words() {
    let words = fs::read_to_string(place("assistant-packs/words.json")).unwrap();
    let words: BTreeMap<String, Vec<String>> = serde_json::from_str(&words).unwrap();
    let files = texts("bad");
    assert!(files.keys().eq(words.keys()));
    for (name, text) in files {
        assert_eq!(said(&text), words[&name], "{name}");
    }
}

#[test]
fn a_pack_stands_in_the_folder_of_its_name() {
    let text = texts("good").remove("left-empty").unwrap();
    let (catalog, problems) = read_files([(HOME.to_owned(), text.clone())]);
    assert_eq!(problems, Vec::<Problem>::new());
    assert!(catalog.assistant_packs.contains_key("shelf-check"));
    assert_eq!(check(&catalog), Vec::<Problem>::new());
    let elsewhere = "assistant-packs/other/pack.yaml";
    let (catalog, problems) = read_files([(elsewhere.to_owned(), text)]);
    let message = format!("shelf-check belongs in {HOME}");
    assert_eq!(problems, [Problem::of_file(elsewhere, message)]);
    assert!(catalog.assistant_packs.is_empty());
}

#[test]
fn what_is_wrong_with_a_pack_is_a_problem_of_its_file() {
    let text = texts("good").remove("left-empty").unwrap();
    let text = text.replace("cannot: It orders nothing.", "cannot: ''");
    let (catalog, _) = read_files([(HOME.to_owned(), text)]);
    let expected = Problem::at(HOME, "cannot", "Say what it cannot do.");
    assert_eq!(check(&catalog), [expected]);
}

#[test]
fn a_pack_is_smaller_than_other_files() {
    let text = format!("# {}\n", "x".repeat(LARGEST_PACK));
    let refused = read_assistant_pack(HOME, &text);
    assert_eq!(refused, Err(Problem::of_file(HOME, "is larger than 64 KB")));
}

#[test]
fn the_catalog_describes_the_form_that_is_read_here() {
    let kept = fs::read_to_string(place("assistant-pack.v1.json")).unwrap();
    let kept: Value = serde_json::from_str(&kept).unwrap();
    let form = serde_json::to_value(schemars::schema_for!(AssistantPack)).unwrap();
    assert!(
        kept == form,
        "put this into schema/assistant-pack.v1.json of the catalog and into its copy here:\n{form:#}"
    );
}
