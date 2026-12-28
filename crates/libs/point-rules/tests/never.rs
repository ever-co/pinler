// SPDX-License-Identifier: Apache-2.0
//! The list of what is never in a score, against names that were typed by hand.

#![allow(clippy::expect_used, reason = "a test stops at a row it cannot read")]

use ever_pinler_point_rules::Never;
use serde::Deserialize;

const NEVER: &str = include_str!("../../../modules/scoring/data/never.yaml");
const NAMES: &str = include_str!("../../../modules/scoring/tests/never.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    article: String,
    says: String,
    #[serde(default)]
    refused: Vec<String>,
    #[serde(default)]
    allowed: Vec<String>,
}

#[test]
fn what_the_law_protects_is_refused_and_what_somebody_did_is_not() {
    let never = Never::read(NEVER).expect("the list");
    let rows: Vec<Row> = serde_json::from_str(NAMES).expect("the names");
    assert!(rows.iter().any(|row| !row.allowed.is_empty()));
    for article in ["9", "10"] {
        let mut names = rows.iter().filter(|row| row.article == article);
        assert!(names.any(|row| !row.refused.is_empty()), "{article}");
    }
    for row in &rows {
        for name in &row.refused {
            assert!(never.refuses(name).is_some(), "{}: {name}", row.says);
        }
        for name in &row.allowed {
            assert_eq!(never.refuses(name), None, "{}: {name}", row.says);
        }
    }
}
