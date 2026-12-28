// SPDX-License-Identifier: Apache-2.0
//! Ready assistants, `assistant-packs/<id>/pack.yaml`. What a pack is and what is wrong with one stands in the contract
//! `agents-api`. Here a file becomes a pack, and what does not fit its form is said in the words that the check of the
//! catalog repository uses too. `tests/files/assistant-packs` holds both to them.

use ever_pinler_agents_api::{AssistantPack, LARGEST_PACK};
use serde_json::Value;
use serde_path_to_error::{Path, Segment};

use crate::Problem;
use crate::read::{is_smaller_than, yaml};

const NOT_KNOWN: &str = "A pack has no such field.";
const MISSING: &str = "This field is missing.";
const DOES_NOT_FIT: &str = "This value does not fit here.";

/// Reads the file of one ready assistant. Whether it makes sense is asked with [`AssistantPack::problems`].
pub fn read_assistant_pack(path: &str, text: &str) -> Result<AssistantPack, Problem> {
    is_smaller_than(LARGEST_PACK, path, text)?;
    let file: Value = yaml(path, text)?;
    pack_of(path, &file)
}

/// A pack out of the packed bundle. One in a newer form than this crate reads is refused.
pub(crate) fn packed_pack(place: &str, entry: &str) -> Result<AssistantPack, Problem> {
    let file: Value =
        serde_json::from_str(entry).map_err(|error| Problem::of_file(place, error.to_string()))?;
    let pack = pack_of(place, &file)?;
    let mut problems = pack.problems().into_iter();
    match problems.find(|problem| problem.path == "schema") {
        Some(problem) => Err(Problem::at(place, "schema", problem.message)),
        None => Ok(pack),
    }
}

fn pack_of(path: &str, file: &Value) -> Result<AssistantPack, Problem> {
    serde_path_to_error::deserialize(file).map_err(|error| {
        let field = dotted(error.path());
        misfit(path, &field, &error.inner().to_string())
    })
}

/// The first thing that does not fit. The library tells the three cases apart in its words only.
fn misfit(path: &str, field: &str, said: &str) -> Problem {
    if said.starts_with("unknown field ") {
        return Problem::at(path, field, NOT_KNOWN);
    }
    let missing = said.strip_prefix("missing field `");
    let Some((name, _)) = missing.and_then(|rest| rest.split_once('`')) else {
        return Problem::at(path, field, DOES_NOT_FIT);
    };
    let field = if field.is_empty() {
        name.to_owned()
    } else {
        format!("{field}.{name}")
    };
    Problem::at(path, &field, MISSING)
}

/// A place in the file as the sentences about a pack write it: `plan.1.do`, the first step being 0.
fn dotted(path: &Path) -> String {
    let parts = path.iter().filter_map(|segment| match segment {
        Segment::Seq { index } => Some(index.to_string()),
        Segment::Map { key } => Some(key.clone()),
        Segment::Enum { .. } | Segment::Unknown => None,
    });
    parts.collect::<Vec<_>>().join(".")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn packed() -> Value {
        json!({
            "schema": 1,
            "id": "shelf-check",
            "version": "1.0.0",
            "name": "Shelf check",
            "does": "Names what runs low.",
            "cannot": "It orders nothing.",
            "job": "Read the list.",
            "looks": ["shelf.stock"],
            "most": { "run-usd": 0.1 },
            "plan": [{ "id": "stock", "do": "shelf.stock", "words": "Read what is on the shelf" }],
            "done-when": "Every shelf was read.",
        })
    }

    #[test]
    fn a_pack_of_the_bundle_in_a_newer_form_is_left_out() {
        let place = "assistant-packs/shelf-check";
        let read = packed_pack(place, &packed().to_string());
        assert_eq!(read.expect("a pack").id, "shelf-check");
        let mut newer = packed();
        newer["schema"] = json!(2);
        let refused = packed_pack(place, &newer.to_string());
        let message = "This Pinler reads packs of the format 1.";
        assert_eq!(refused, Err(Problem::at(place, "schema", message)));
        newer["steps"] = json!([]);
        let refused = packed_pack(place, &newer.to_string());
        assert_eq!(refused, Err(Problem::at(place, "steps", NOT_KNOWN)));
    }
}
