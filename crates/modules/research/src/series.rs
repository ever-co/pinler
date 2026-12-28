// SPDX-License-Identifier: Apache-2.0
//! The series of a run: what makes two runs measure the same thing, so they can be compared and their costs counted
//! together. It is the hash the old app wrote, byte for byte, so the series of runs it stored stay the same.

use ever_pinler_projects_api::Project;
use serde_json::{Map, Value, json};

/// SHA-256 over the place of the project, the supplier, the operation, whether a sample was imported, and the input
/// without the sample. Imported snapshots have their own collection method, distinct from a live crawl.
pub(crate) fn series_of(
    project: &Project,
    provider: &str,
    capability: &str,
    input: &Map<String, Value>,
    sample_fields: &[String],
) -> String {
    let is_sample = |field: &String| sample_fields.contains(field);
    let selector: Map<String, Value> = input
        .iter()
        .filter(|(field, _)| !is_sample(field))
        .map(|(field, value)| (field.clone(), value.clone()))
        .collect();
    let has_sample = input.keys().any(is_sample);
    let identity = json!([
        project.domain,
        project.market,
        project.language,
        provider,
        capability,
        has_sample,
        selector,
    ]);
    ever_pinler_stable_json::sha256(&identity)
}

/// Whether a text is a series: 64 small hexadecimal digits.
pub(crate) fn is_series(text: &str) -> bool {
    let is_digit = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
    text.len() == 64 && text.bytes().all(is_digit)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::WorkspaceId;
    use ever_pinler_projects_api::ProjectId;
    use ever_pinler_test_utils::TEST_NOW;
    use uuid::Uuid;

    use super::*;

    fn project() -> Project {
        Project {
            id: ProjectId(Uuid::nil()),
            workspace_id: WorkspaceId(Uuid::nil()),
            name: "Harbor Cafe".to_owned(),
            domain: "harbor-cafe.example.com".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        }
    }

    fn input(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(map) => map,
            _ => Map::new(),
        }
    }

    #[test]
    fn the_series_is_the_hash_the_old_app_wrote() {
        let asked = input(json!({ "keyword": "espresso beans", "depth": 10 }));
        let series = series_of(&project(), "metered-sample", "keyword-rank", &asked, &[]);
        // sha256 of ["harbor-cafe.example.com","US","en","metered-sample","keyword-rank",false,{"depth":10,"keyword":"espresso beans"}]
        let old = ever_pinler_stable_json::sha256(&json!([
            "harbor-cafe.example.com", "US", "en", "metered-sample", "keyword-rank", false,
            { "depth": 10, "keyword": "espresso beans" }
        ]));
        assert_eq!(series, old);
        assert!(is_series(&series));
    }

    #[test]
    fn a_sample_changes_the_shape_and_not_the_selector() {
        let fields = vec!["html".to_owned()];
        let live = input(json!({ "url": "https://harbor-cafe.example.com/" }));
        let imported =
            input(json!({ "url": "https://harbor-cafe.example.com/", "html": "<p>menu</p>" }));
        let other_sample =
            input(json!({ "url": "https://harbor-cafe.example.com/", "html": "<p>hours</p>" }));
        let live = series_of(&project(), "page-sample", "audit", &live, &fields);
        let imported = series_of(&project(), "page-sample", "audit", &imported, &fields);
        let other_sample = series_of(&project(), "page-sample", "audit", &other_sample, &fields);
        assert_ne!(live, imported);
        assert_eq!(imported, other_sample);
    }

    #[test]
    fn only_small_hexadecimal_digits_make_a_series() {
        assert!(is_series(&"a".repeat(64)));
        assert!(!is_series(&"A".repeat(64)));
        assert!(!is_series(&"a".repeat(63)));
        assert!(!is_series(&"g".repeat(64)));
    }
}
