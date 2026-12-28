// SPDX-License-Identifier: Apache-2.0
//! What the agent tools of the module tell an agent: the description of each tool and of each of its inputs, in the
//! words the old tools used, as `contracts/tools/schemas` records them.

use std::collections::BTreeSet;
use std::path::Path;

use ever_pinler_module_api::tools_of;
use serde_json::Value;

use crate::SubmissionsModule;

/// Inputs whose old words gave way to the sentence of the old API, which the tool now shares with the operation: the
/// tool, the old words, and the words an agent reads now.
const SAID_AS_THE_API_SAYS: [(&str, &str, &str); 6] = [
    (
        "get_destination",
        "Destination id from search_destinations or recommend_destinations, such as github:owner/repo.",
        "Destination identifier, such as github:owner/repo or registry:name.",
    ),
    (
        "recommend_destinations",
        "fit (default) orders by score; authority by referring domains and reach by visits a month, measured sites first.",
        "fit (default) orders by score. authority orders measured sites by referring domains and reach by visits a month, with unmeasured destinations after them in fit order.",
    ),
    (
        "save_submission_campaign",
        "Ranking that orders the targets. Defaults to fit.",
        "Ranking that orders the targets, as in recommendDestinations.",
    ),
    (
        "save_submission_campaign",
        "Targets to aim at, approved ones included. Defaults to 25.",
        "Targets the campaign aims at, approved ones included. Saving proposes destinations until the list reaches it.",
    ),
    (
        "save_submission_campaign",
        "The window: the last 24 hours or the last 7 days.",
        "The window, the last 24 hours or the last 7 days.",
    ),
    (
        "record_submission_result",
        "Such as https://github.com/owner/list/pull/123, or the registry address the handoff names.",
        "Pull request or issue address on the destination's repository, or an https listing or confirmation page.",
    ),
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

fn recorded(tool: &str) -> Option<Value> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/tools/schemas");
    let text = std::fs::read_to_string(folder.join(format!("{tool}.json"))).ok()?;
    Some(serde_json::from_str(&text).expect("a record is JSON"))
}

#[test]
fn every_recorded_tool_tells_an_agent_what_the_old_one_told() {
    let (tools, problems) = tools_of(&SubmissionsModule);
    assert_eq!(problems, Vec::<String>::new());
    let mut compared = 0;
    for tool in &tools {
        let name = tool.note.name.as_str();
        let Some(record) = recorded(name) else {
            continue;
        };
        compared += 1;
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
            let given = SAID_AS_THE_API_SAYS
                .iter()
                .find(|(owner, was, _)| *owner == name && *was == old)
                .map_or(old.as_str(), |(_, _, now)| *now);
            assert!(words.contains(given), "{name} no longer says {given:?}");
        }
    }
    assert_eq!(compared, 43, "the recorded tools of the module");
}

#[test]
fn an_input_that_gave_way_names_its_tool_and_its_new_words() {
    for (tool, was, now) in SAID_AS_THE_API_SAYS {
        let record = recorded(tool).expect("the tool is recorded");
        let mut old_words = BTreeSet::new();
        descriptions(&record["inputSchema"], &mut old_words);
        assert!(old_words.contains(was), "{tool} never said {was:?}");
        assert_ne!(was, now);
    }
}
