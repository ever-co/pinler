// SPDX-License-Identifier: Apache-2.0
//! The schemas beside the data files are those of the types that read them.

#![allow(clippy::expect_used, reason = "a test stops where it fails")]

use std::fs;
use std::path::Path;

use ever_pinler_number_rules::Rules;

fn check(name: &str, schema: &schemars::Schema, kept: &str) {
    let mut right = serde_json::to_string_pretty(schema).expect("a schema");
    right.push('\n');
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let is_right = kept.replace("\r\n", "\n") == right;
    if !is_right {
        fs::write(&file, right).expect("a file");
    }
    assert!(
        is_right,
        "{name} is another one now, copy it from {}",
        file.display()
    );
}

#[test]
fn the_schema_of_the_rules_is_the_one_beside_them() {
    let kept = include_str!("../../../modules/signals/data/number-rules.schema.json");
    check(
        "number-rules.schema.json",
        &schemars::schema_for!(Rules),
        kept,
    );
}
