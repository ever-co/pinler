// SPDX-License-Identifier: Apache-2.0
//! The schemas beside the data files are those of the types that read them.

#![allow(clippy::expect_used, reason = "a test stops where it fails")]

use std::fs;
use std::path::Path;

use ever_pinler_form_check::{CountryNames, NeverAsk, PageTexts, Robots, SpamWords};

fn is_kept(name: &str, schema: &schemars::Schema, kept: &str) -> bool {
    let mut right = serde_json::to_string_pretty(schema).expect("a schema");
    right.push('\n');
    let is_right = kept.replace("\r\n", "\n") == right;
    if !is_right {
        let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        fs::write(file, right).expect("a file");
    }
    is_right
}

#[test]
fn the_schemas_are_those_beside_the_files() {
    macro_rules! kept {
        ($name:literal, $schema:expr) => {{
            let kept = include_str!(concat!("../../../modules/forms/data/", $name));
            ($name, is_kept($name, &$schema, kept))
        }};
    }
    let all = [
        kept!("never-ask.schema.json", NeverAsk::schema()),
        kept!("spam-words.schema.json", SpamWords::schema()),
        kept!("robots.schema.json", Robots::schema()),
        kept!("page-texts.schema.json", PageTexts::schema()),
        kept!("countries.schema.json", CountryNames::schema()),
    ];
    let others: Vec<&str> = all
        .iter()
        .filter(|(_, is_right)| !is_right)
        .map(|(name, _)| *name)
        .collect();
    let folder = env!("CARGO_TARGET_TMPDIR");
    assert_eq!(others, Vec::<&str>::new(), "copy these from {folder}");
}
