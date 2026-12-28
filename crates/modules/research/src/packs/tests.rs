// SPDX-License-Identifier: Apache-2.0
//! Which files are research packs and which are refused, as the old tests had them.

use std::fs;

use ever_pinler_plugin_api::settings::Choices;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::json;
use tempfile::TempDir;

use super::*;

fn check() -> Value {
    json!({
        "id": "store", "name": "{{name}} audit", "kind": "page", "providerId": "page-audit", "capability": "audit",
        "input": { "url": "https://{{domain}}", "maxPages": 1 },
    })
}

fn pack() -> Value {
    json!({
        "schemaVersion": 1, "id": "sample-pack", "revision": 2, "name": "Store", "category": "industry",
        "description": "Track the shop homepage.", "checks": [check()],
    })
}

/// The JSON with these members in place of its own.
fn with(mut value: Value, members: &Value) -> Value {
    let changed = members.as_object().expect("members");
    let into = value.as_object_mut().expect("an object");
    into.extend(changed.clone());
    value
}

fn with_check(members: &Value) -> Value {
    with(pack(), &json!({ "checks": [with(check(), members)] }))
}

/// The packs of an installation with this one file.
fn loaded(pack: &Value) -> Result<Vec<Pack>, String> {
    let folder = TempDir::new().expect("a folder");
    let file = folder.path().join("pack.json");
    fs::write(&file, pack.to_string()).expect("the file");
    load(&file.to_string_lossy())
}

fn audit() -> Offer {
    Offer::new("audit", "Site audit.").fields(vec![
        Field::text("url", "Starting URL").required(),
        Field::whole("maxPages", "Pages"),
        Field::select(
            "discovery",
            "Discovery",
            Choices::plain(&["links", "sitemap"]),
        ),
    ])
}

/// Why this pack of an operator is not offered: it breaks a rule, or the suppliers do not take its input.
fn problem(pack: &Value) -> Option<String> {
    let audit = audit();
    let found = match loaded(pack) {
        Ok(found) => found,
        Err(sentence) => return Some(sentence),
    };
    let offer = |provider: &str, capability: &str| {
        let is_audit = (provider, capability) == ("page-audit", "audit");
        is_audit.then_some(&audit)
    };
    found.last().and_then(|pack| pack.problem(offer))
}

#[test]
fn the_built_in_packs_are_there_before_those_of_the_operator() {
    let found = loaded(&pack()).expect("three packs");
    let ids: Vec<_> = found.iter().map(|pack| pack.id.as_str()).collect();
    assert_eq!(ids, ["retail-discovery", "search-es", "sample-pack"]);
    assert_eq!(found[2].revision, 2);
    assert!(found[2].file.is_some() && found[0].file.is_none());
    assert_eq!(problem(&pack()), None);
}

#[test]
fn a_check_is_filled_in_with_the_fields_of_the_project() {
    let found = loaded(&pack()).expect("three packs");
    let project = Project {
        id: ProjectId(Uuid::from_u128(1)),
        workspace_id: two_workspaces()[0].id,
        name: "Shop".to_owned(),
        domain: "example.org".to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    };
    let filled = found[2].checks[0].resolve(&found[2], &project);
    assert_eq!(filled.name, "Shop audit");
    let input = json!({ "url": "https://example.org", "maxPages": 1 });
    assert_eq!(Value::Object(filled.input), input);
}

#[test]
fn what_is_no_pack_or_fits_no_supplier_says_why() {
    let cases = [
        (
            with(pack(), &json!({ "id": "retail-discovery" })),
            "Duplicate research pack ID: retail-discovery",
        ),
        (
            with(pack(), &json!({ "schemaVersion": 2 })),
            "Invalid schemaVersion in research pack sample-pack.",
        ),
        (
            with(pack(), &json!({ "category": "locale" })),
            "A locale pack requires a language or market.",
        ),
        (
            with(pack(), &json!({ "checks": [check(), check()] })),
            "Duplicate research pack check: store",
        ),
        (
            with(pack(), &json!({ "checks": [] })),
            "Invalid checks in research pack sample-pack.",
        ),
        (
            with(pack(), &json!({ "language": "english" })),
            "Invalid language in research pack sample-pack.",
        ),
        (
            with_check(&json!({ "capability": "missing" })),
            "Unknown provider operation in pack sample-pack: store",
        ),
        (
            with_check(&json!({ "name": "{{tenantKey}}" })),
            "Unknown project field in a research pack.",
        ),
        (
            with_check(&json!({ "name": "{{name audit" })),
            "Malformed project field in pack sample-pack",
        ),
        (
            with_check(&json!({ "input": { "maxPages": "three" } })),
            "Invalid operation field in pack sample-pack: maxPages",
        ),
        (
            with_check(&json!({ "input": { "discovery": "invalid" } })),
            "Invalid operation field in pack sample-pack: discovery",
        ),
        (
            with_check(&json!({ "input": { "maxPages": 2 } })),
            "Missing pack input: url",
        ),
    ];
    for (pack, sentence) in cases {
        assert_eq!(problem(&pack).as_deref(), Some(sentence), "{pack}");
    }
    let unknown = with(pack(), &json!({ "owner": "somebody" }));
    let refused = problem(&unknown).expect("an unknown member");
    assert!(
        refused.starts_with("This file is no research pack: "),
        "{refused}"
    );
}

#[test]
fn a_file_is_named_by_its_whole_path_and_has_to_be_there() {
    assert_eq!(load("relative/pack.json"), Err(NOT_ABSOLUTE.to_owned()));
    let folder = TempDir::new().expect("a folder");
    let missing = folder.path().join("missing.json");
    let refused = load(&missing.to_string_lossy()).expect_err("no such file");
    assert!(refused.contains("missing.json: "), "{refused}");
    assert_eq!(load(" , ").map(|packs| packs.len()), Ok(2));
}
