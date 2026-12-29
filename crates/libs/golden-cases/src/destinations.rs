// SPDX-License-Identifier: Apache-2.0
//! The destinations used by the recorded submissions, in the order that broke ties in the old app.

use std::error::Error;

use ever_pinler_catalog_api::read_bundle;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Entry {
    path: String,
    id: String,
}

/// Reads the recorded set from the same bundle as the server. An absent or repeated id fails the test.
///
/// # Panics
///
/// When the manifest changes order or one of the reviewed revisions changes again.
pub fn legacy_destinations<T>(
    source: impl Fn(String, Value) -> T,
) -> Result<Vec<T>, Box<dyn Error>> {
    let entries: Vec<Entry> =
        serde_json::from_str(include_str!("../../../../catalog/legacy-destinations.json"))?;
    assert_eq!(entries.len(), 98);
    assert!(
        entries
            .windows(2)
            .all(|pair| { pair[0].path.encode_utf16().lt(pair[1].path.encode_utf16()) })
    );
    let bundle = read_bundle(include_bytes!(
        "../../../../catalog/pinler-catalog.json.zst"
    ))?;
    let mut destinations = bundle.catalog.destinations;
    let mut sources = Vec::with_capacity(entries.len());
    for entry in entries {
        let destination = destinations
            .remove(&entry.id)
            .ok_or_else(|| format!("Missing or repeated destination: {}", entry.id))?;
        let mut value = serde_json::to_value(destination)?;
        recorded_revision(&entry.id, &mut value)?;
        sources.push(source(entry.path, value));
    }
    Ok(sources)
}

/// The recordings predate three revisions. Restore only what the rankings, changes and hashes
/// include. The full catalog test still reads the current playbooks without this adjustment.
fn recorded_revision(id: &str, value: &mut Value) -> Result<(), Box<dyn Error>> {
    if !matches!(
        id,
        "directory:ai-agents-list" | "directory:dang-ai" | "platform:twelve-tools"
    ) {
        return Ok(());
    }
    assert_eq!(value["revision"], 2, "{id}");
    assert_eq!(value["verifiedAt"], "2026-12-20", "{id}");
    value["revision"] = json!(1);
    value["verifiedAt"] = json!("2026-12-07");
    if id == "directory:ai-agents-list" {
        let checklist = value["policy"]["checklist"]
            .as_array_mut()
            .ok_or("Missing AI Agents List checklist")?;
        assert_eq!(
            checklist.pop(),
            Some(json!("The first check is free and needs no card."))
        );
    }
    Ok(())
}
