// SPDX-License-Identifier: Apache-2.0
//! What the agent tools of the module tell an agent: the description of each tool and of each of its inputs, in the
//! words the old tools used, as `contracts/tools/schemas` records them.

use std::collections::BTreeSet;
use std::path::Path;

use ever_pinler_module_api::tools_of;

use super::*;

/// The tools without a record: the old app never said first what writing with a model costs, and it brought no earlier
/// version of an article back.
const NEW: [&str; 3] = [
    "price_content_article",
    "price_article_tool",
    "restore_content_article_version",
];

/// Every description in a schema, wherever it stands.
fn descriptions(schema: &Value, found: &mut BTreeSet<String>) {
    match schema {
        Value::Object(members) => {
            for (name, member) in members {
                if let (true, Some(words)) = (name == "description", member.as_str()) {
                    found.insert(words.to_owned());
                }
                descriptions(member, found);
            }
        }
        Value::Array(items) => {
            for item in items {
                descriptions(item, found);
            }
        }
        _ => {}
    }
}

fn recorded(tool: &str) -> Value {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/tools/schemas");
    let text = std::fs::read_to_string(folder.join(format!("{tool}.json")));
    let text = text.unwrap_or_else(|_| unreachable!("the old app had no tool {tool}"));
    serde_json::from_str(&text).expect("a record is JSON")
}

#[test]
fn every_tool_tells_an_agent_what_the_old_one_told() {
    let (tools, problems) = tools_of(&ContentModule);
    assert_eq!(problems, Vec::<String>::new());
    for tool in &tools {
        let name = tool.note.name.as_str();
        if NEW.contains(&name) {
            continue;
        }
        let record = recorded(name);
        assert_eq!(
            Some(tool.description.as_str()),
            record["description"].as_str(),
            "{name}"
        );
        let mut old_words = BTreeSet::new();
        descriptions(&record["inputSchema"], &mut old_words);
        let mut words = BTreeSet::new();
        descriptions(&tool.input, &mut words);
        for old in old_words {
            assert!(words.contains(&old), "{name} no longer says {old:?}");
        }
    }
}
