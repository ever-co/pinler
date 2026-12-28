// SPDX-License-Identifier: Apache-2.0
//! The address check against made-up name servers, read from the files beside the plugin.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use ever_pinler_catalog_api::{Catalog, Place, Problem, Rates, read_files};
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_tools_native_email::{EmailRunner, ToolsEmail};
use ever_pinler_test_utils::{call_in, two_workspaces};
use ever_pinler_tool_runner_api::{
    INPUT_REFUSED, Keys, Outcome, RunAnswer, RunRequest, ToolRunner,
};
use ever_pinler_tool_template::check_catalog;
use serde_json::{Map, Value, json};

const NAME_SERVERS: &str = r#"{
  "about": "Made-up name servers: two domains exist, one does not, one cannot be reached.",
  "exchanges": [],
  "dns": {
    "example.com": ["v=spf1 -all"],
    "roe.test": [],
    "gone.test": { "reason": "name_not_found" },
    "slow.test": { "reason": "name_not_resolved" }
  }
}"#;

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

/// The files beside the plugin, with the job they do.
fn catalog() -> Catalog {
    let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for folder in ["catalog", "tests/catalog"] {
        let root = crate_folder.join(folder);
        add_files(&root, &root, &mut files);
    }
    let (catalog, problems) = read_files(files);
    assert_eq!(problems, Vec::<Problem>::new());
    catalog
}

fn precheck(catalog: &Catalog, emails: &[&str]) -> RunRequest {
    let tool = catalog.tools["email.precheck"].clone();
    let mut provider = catalog.provider_of(&tool).unwrap().clone();
    let roles = provider.words.get("roles").cloned().unwrap();
    let words = json!({ "disposable": { "throwaway.test": true }, "roles": roles });
    provider.words = serde_json::from_value(words).unwrap();
    RunRequest {
        job: catalog.job_of(&tool).map(std::borrow::Cow::into_owned),
        provider,
        tool,
        input: serde_json::from_value::<Map<String, Value>>(json!({ "emails": emails })).unwrap(),
        open: Map::new(),
        keys: Keys::default(),
        place: Place::First,
        keep_raw: false,
        rates: Rates::default(),
    }
}

fn rows(answer: &RunAnswer) -> Value {
    let Outcome::Found(found) = &answer.outcome else {
        return Value::Null;
    };
    found.job.clone().unwrap()
}

#[test]
fn the_files_beside_the_plugin_are_whole() {
    let catalog = catalog();
    assert_eq!(check_catalog(&catalog), Vec::<Problem>::new());
    let tools: Vec<&String> = catalog.tools.keys().collect();
    assert_eq!(tools, ["email.precheck"]);
    assert!(
        catalog.tools["email.precheck"].personal,
        "an address names a person"
    );
}

#[tokio::test]
async fn each_address_is_kept_or_dropped_with_its_reason() {
    let catalog = catalog();
    let recorded = Arc::new(Recorded::from_files(&[NAME_SERVERS]));
    let runner = EmailRunner::new(recorded.clone());
    let [workspace, _] = two_workspaces();
    let emails = [
        "Jane.Roe@Example.com",
        "jane.roe@example.com",
        "not an address",
        "joe@gone.test",
        "jo@mail.throwaway.test",
        "Info+news@roe.test",
        "ann@slow.test",
    ];
    let answer = runner
        .run(&call_in(&workspace), precheck(&catalog, &emails))
        .await
        .unwrap();
    let expected = json!([
        { "email": "Jane.Roe@example.com", "keep": true },
        { "email": "jane.roe@example.com", "keep": false, "reason": "The same address stands earlier in the list." },
        { "email": "not an address", "keep": false, "reason": "The address has no valid form." },
        { "email": "joe@gone.test", "keep": false, "reason": "The domain does not exist." },
        { "email": "jo@mail.throwaway.test", "keep": false, "reason": "The domain hands out throwaway addresses." },
        { "email": "Info+news@roe.test", "keep": true, "reason": "A role address, not a person." },
        { "email": "ann@slow.test", "keep": true }
    ]);
    assert_eq!(rows(&answer), expected);
    assert_eq!(answer.calls, 4, "each domain once, the throwaway one never");
    assert_eq!(recorded.asked().len(), 0, "no call over the web");
}

#[tokio::test]
async fn a_request_without_addresses_is_refused_with_a_sentence() {
    let catalog = catalog();
    let runner = EmailRunner::new(Arc::new(Recorded::from_files(&[NAME_SERVERS])));
    let [workspace, _] = two_workspaces();
    let mut empty = precheck(&catalog, &[]);
    let refused = runner
        .run(&call_in(&workspace), empty.clone())
        .await
        .unwrap_err();
    let person = refused.person.as_deref();
    assert_eq!(
        (refused.code.as_ref(), person),
        (INPUT_REFUSED, Some("Give a list of email addresses."))
    );
    empty.tool.id = "email.verify".to_owned();
    assert!(runner.price(&call_in(&workspace), empty).await.is_err());
}

#[test]
fn it_registers_what_its_manifest_says() {
    assert_eq!(registration_problems(&ToolsEmail), Vec::<String>::new());
    assert!(!ToolsEmail.manifest().fake);
}
