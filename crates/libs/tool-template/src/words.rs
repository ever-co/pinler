// SPDX-License-Identifier: Apache-2.0
//! Word lists of a service, which several tools translate with: `$words: countries` stands for the list `countries` of the
//! file of the service.

use std::borrow::Cow;

use ever_pinler_catalog_api::{Named, Tool};
use serde_json::{Map, Value};

use crate::template::TemplateError;

/// The word lists of a service.
pub(crate) type WordLists = Named<Map<String, Value>>;

/// The tool with every named word list put in its place.
pub(crate) fn with_word_lists<'a>(
    tool: &'a Tool,
    words: &WordLists,
) -> Result<Cow<'a, Tool>, TemplateError> {
    let written =
        serde_json::to_value(tool).map_err(|error| TemplateError::NotValid(error.to_string()))?;
    if !names_a_list(&written) {
        return Ok(Cow::Borrowed(tool));
    }
    let filled = put_lists(written, words)?;
    let tool = serde_json::from_value(filled)
        .map_err(|error| TemplateError::NotValid(error.to_string()))?;
    Ok(Cow::Owned(tool))
}

fn names_a_list(value: &Value) -> bool {
    match value {
        Value::Object(members) => {
            let is_name = members.get("$words").is_some_and(Value::is_string);
            is_name || members.values().any(names_a_list)
        }
        Value::Array(entries) => entries.iter().any(names_a_list),
        _ => false,
    }
}

fn put_lists(value: Value, words: &WordLists) -> Result<Value, TemplateError> {
    match value {
        Value::Object(members) => {
            let mut made = Map::new();
            for (name, member) in members {
                let member = match (name.as_str(), member) {
                    ("$words", Value::String(list)) => {
                        let found = words.get(&list).cloned().map(Value::Object);
                        let message = || format!("the file of the service has no word list {list}");
                        found.ok_or_else(|| TemplateError::NotValid(message()))?
                    }
                    (_, member) => put_lists(member, words)?,
                };
                made.insert(name, member);
            }
            Ok(Value::Object(made))
        }
        Value::Array(entries) => {
            let entries = entries.into_iter().map(|one| put_lists(one, words));
            entries.collect::<Result<_, _>>().map(Value::Array)
        }
        other => Ok(other),
    }
}
