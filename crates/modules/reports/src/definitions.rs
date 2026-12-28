// SPDX-License-Identifier: Apache-2.0
//! The definitions of reports: the one every installation has, and those an operator adds as JSON files named in
//! `PINLER_REPORT_DEFINITIONS`, read as the old loader read them.

use std::path::Path;

use ever_pinler_research_data_api::Bucket;
use serde::Serialize;
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa::openapi::schema::{Object, ObjectBuilder, Type};

use crate::views::BucketName;

/// The setting that names the files of more definitions, separated by commas.
pub(crate) const SETTING: &str = "PINLER_REPORT_DEFINITIONS";

/// The one dataset a definition reads.
const DATASET: &str = "answer-citation-evidence";

const NOT_AN_OBJECT: &str = "Invalid reporting extension.";
const UNSUPPORTED: &str = "Unsupported reporting extension definition.";
const DUPLICATE: &str = "Duplicate reporting extension ID.";

/// The fields of a definition, and nothing else.
const FIELDS: [&str; 7] = [
    "version",
    "id",
    "title",
    "description",
    "capability",
    "groupBy",
    "include",
];

/// How the answers of a report are grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) enum GroupBy {
    /// By question.
    #[serde(rename = "question")]
    Question,
    /// By question, then engine.
    #[serde(rename = "question-engine")]
    QuestionEngine,
}

/// A report: which buckets of the classified answers it takes, and how it groups them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Definition {
    /// Always 1.
    #[schema(schema_with = first_version)]
    pub(crate) version: u8,
    /// Its id.
    #[schema(pattern = "^[a-z][a-z0-9-]{1,63}$")]
    pub(crate) id: String,
    /// What a person reads above it.
    #[schema(min_length = 1, max_length = 100)]
    pub(crate) title: String,
    /// What it shows.
    #[schema(min_length = 1, max_length = 500)]
    pub(crate) description: String,
    /// The dataset it reads: always `answer-citation-evidence`.
    #[schema(schema_with = dataset)]
    pub(crate) capability: String,
    /// How it groups.
    pub(crate) group_by: GroupBy,
    /// The buckets it takes, one to eight, each once.
    #[schema(value_type = BTreeSet<BucketName>, min_items = 1)]
    pub(crate) include: Vec<Bucket>,
}

fn first_version() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::Integer)
        .enum_values(Some([1]))
        .build()
}

fn dataset() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some([DATASET]))
        .build()
}

/// The report every installation has.
pub(crate) fn topic_gaps() -> Definition {
    Definition {
        version: 1,
        id: ever_pinler_reports_api::TOPIC_GAPS.to_owned(),
        title: "Answer topic gaps".to_owned(),
        description: "Observed buyer questions where a complete answer source list cited a competing site and contained no project citation.".to_owned(),
        capability: DATASET.to_owned(),
        group_by: GroupBy::Question,
        include: vec![Bucket::CompetingNoOwned],
    }
}

/// Every definition: the built-in one, then those of the files named in `setting`, in their order. The first file that
/// cannot be read, holds no definition, or repeats an id stops the reading with its sentence.
pub(crate) fn load(setting: Option<&str>) -> Result<Vec<Definition>, String> {
    let mut found = vec![topic_gaps()];
    let paths = setting.unwrap_or_default().split(',').map(str::trim);
    for path in paths.filter(|path| !path.is_empty()) {
        let text = std::fs::read_to_string(Path::new(path)).map_err(|error| error.to_string())?;
        let value: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        let definition = definition_of(&value)?;
        if found.iter().any(|known| known.id == definition.id) {
            return Err(DUPLICATE.to_owned());
        }
        found.push(definition);
    }
    Ok(found)
}

/// A definition from the JSON of a file, as the old loader checked it.
pub(crate) fn definition_of(value: &Value) -> Result<Definition, String> {
    let fields = value.as_object().ok_or(NOT_AN_OBJECT)?;
    checked(fields).ok_or_else(|| UNSUPPORTED.to_owned())
}

fn checked(fields: &Map<String, Value>) -> Option<Definition> {
    let only_known = fields.keys().all(|key| FIELDS.contains(&key.as_str()));
    let is_first_version = fields.get("version").and_then(Value::as_f64) == Some(1.0);
    let has_dataset = fields.get("capability").and_then(Value::as_str) == Some(DATASET);
    if !(only_known && is_first_version && has_dataset) {
        return None;
    }
    let id = fields
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| is_id(id))?;
    let title = text(fields.get("title"), 100)?;
    let description = text(fields.get("description"), 500)?;
    let group_by = match fields.get("groupBy").and_then(Value::as_str)? {
        "question" => GroupBy::Question,
        "question-engine" => GroupBy::QuestionEngine,
        _ => return None,
    };
    let include = buckets(fields.get("include")?)?;
    Some(Definition {
        version: 1,
        id: id.to_owned(),
        title: title.to_owned(),
        description: description.to_owned(),
        capability: DATASET.to_owned(),
        group_by,
        include,
    })
}

/// `^[a-z][a-z0-9-]{1,63}$`.
fn is_id(id: &str) -> bool {
    let mut letters = id.bytes();
    let starts = letters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase());
    let rest_fits = letters
        .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == b'-');
    starts && rest_fits && (2..=64).contains(&id.len())
}

/// A text with more than spaces, at most `most` signs as a browser counts them, spaces outside included.
fn text(value: Option<&Value>, most: usize) -> Option<&str> {
    let text = value?.as_str()?;
    let has_words = !text.trim().is_empty();
    let fits = text.encode_utf16().count() <= most;
    (has_words && fits).then_some(text)
}

/// One to eight buckets, each once.
fn buckets(value: &Value) -> Option<Vec<Bucket>> {
    let listed = value.as_array().filter(|listed| !listed.is_empty())?;
    let mut found: Vec<Bucket> = Vec::new();
    for item in listed {
        let bucket: Bucket = serde_json::from_value(item.clone()).ok()?;
        if found.contains(&bucket) {
            return None;
        }
        found.push(bucket);
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// What the old loader made of settings and files.
    const RECORDED: &str = include_str!("../../../../tests/golden/reports/definitions.json");
    /// The sentences of the old loader. Any other refusal is one of the system or of the JSON reader, which stops the
    /// reading as well but in its own words.
    const SENTENCES: [&str; 3] = [NOT_AN_OBJECT, UNSUPPORTED, DUPLICATE];

    /// The setting of a case with its file names in the folder of the case; empty names stay as they were.
    fn setting_in(folder: &Path, setting: &str) -> String {
        let names = setting.split(',').map(|name| {
            let name = name.trim();
            if name.is_empty() {
                return " ".to_owned();
            }
            folder.join(name).to_string_lossy().into_owned()
        });
        names.collect::<Vec<_>>().join(",")
    }

    #[test]
    fn settings_and_files_are_read_as_the_old_loader_read_them() {
        let recorded: Value = serde_json::from_str(RECORDED).expect("the recorded cases");
        let cases = recorded["cases"].as_array().expect("cases");
        assert_eq!(cases.len(), 69);
        for case in cases {
            let input = &case["input"][0];
            let name = input["name"].as_str().expect("a name");
            let folder = tempfile::tempdir().expect("a folder");
            for (file, text) in input["files"].as_object().expect("files") {
                let text = text.as_str().expect("a text");
                std::fs::write(folder.path().join(file), text).expect("the file is written");
            }
            for made in input["folders"].as_array().into_iter().flatten() {
                std::fs::create_dir(folder.path().join(made.as_str().expect("a name")))
                    .expect("a folder");
            }
            let setting = input["setting"]
                .as_str()
                .map(|setting| setting_in(folder.path(), setting));
            let found = load(setting.as_deref());
            match (&case["output"], case["error"].as_str()) {
                (Value::Array(wanted), None) => {
                    let found = found.unwrap_or_else(|error| panic!("{name}: {error}"));
                    let found = serde_json::to_value(&found).expect("the definitions");
                    assert_eq!(&found, &Value::Array(wanted.clone()), "{name}");
                }
                (_, Some(sentence)) if SENTENCES.contains(&sentence) => {
                    assert_eq!(found.err().as_deref(), Some(sentence), "{name}");
                }
                (_, Some(_)) => assert!(found.is_err(), "{name}"),
                _ => panic!("{name}: neither definitions nor a refusal"),
            }
        }
    }

    #[test]
    fn an_id_is_two_to_sixty_four_small_letters_digits_or_dashes() {
        for good in ["ab", "a-", "a1", &"a".repeat(64)] {
            assert!(is_id(good), "{good}");
        }
        for bad in ["a", "1a", "-a", "Ab", "a_b", &"a".repeat(65), ""] {
            assert!(!is_id(bad), "{bad}");
        }
    }

    #[test]
    fn a_title_counts_the_units_of_a_browser() {
        let hundred = "😀".repeat(50);
        assert_eq!(text(Some(&json!(hundred)), 100), Some(hundred.as_str()));
        let more = format!("{hundred}a");
        assert_eq!(text(Some(&json!(more)), 100), None);
        assert_eq!(text(Some(&json!("   ")), 100), None);
    }
}
