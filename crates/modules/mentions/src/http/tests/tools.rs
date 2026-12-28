// SPDX-License-Identifier: Apache-2.0
//! What the agent tools of the module tell an agent: the description of each tool, in the words the old tools used, as
//! `contracts/tools/schemas` records them.

use std::path::Path;

use ever_pinler_module_api::tools_of;
use serde_json::Value;

use crate::MentionsModule;

fn recorded(tool: &str) -> Value {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/tools/schemas");
    let text = std::fs::read_to_string(folder.join(format!("{tool}.json")));
    serde_json::from_str(&text.expect("the old tool")).expect("a record is JSON")
}

fn names_of(schema: &Value) -> Vec<&String> {
    let members = schema["properties"].as_object();
    let mut names: Vec<&String> = members.map_or_default(|members| members.keys().collect());
    names.sort();
    names
}

/// What a tool takes beside what the old one took.
const NEW_INPUTS: [(&str, &str); 1] = [("list_cited_pages", "pageId")];

#[test]
fn every_tool_says_and_takes_what_the_old_one_did() {
    let (tools, problems) = tools_of(&MentionsModule);
    assert_eq!(problems, Vec::<String>::new());
    let mut names: Vec<&str> = tools.iter().map(|tool| tool.note.name.as_str()).collect();
    names.sort_unstable();
    let expected = [
        "approve_pitch",
        "approve_pitches",
        "block_domains",
        "check_cited_page",
        "check_placement",
        "check_prospect",
        "delete_outreach_reply",
        "draft_outreach_reply",
        "get_buyer_questions",
        "get_follow_up_settings",
        "get_outreach_report",
        "get_outreach_sender",
        "get_outreach_targeting",
        "get_outreach_thread",
        "get_pitch",
        "get_pitch_handoff",
        "get_prospect",
        "import_prospects",
        "list_blocked_domains",
        "list_cited_pages",
        "list_outreach",
        "list_pitches",
        "list_prospect_contacts",
        "list_prospects",
        "prepare_follow_up",
        "prepare_pitch",
        "record_outreach_reply",
        "record_pitch_sent",
        "redirect_outreach_thread",
        "refresh_prospect_contacts",
        "refresh_prospects",
        "save_buyer_questions",
        "save_follow_up_settings",
        "save_outreach_sender",
        "save_outreach_targeting",
        "skip_pitch",
        "submit_pitch_draft",
        "suggest_buyer_questions",
        "track_buyer_questions",
        "unblock_domains",
        "update_outreach_thread",
        "update_pitch",
        "update_prospect",
        "write_pitch",
    ];
    assert_eq!(names, expected);
    for tool in &tools {
        let name = tool.note.name.as_str();
        let old = recorded(name);
        assert_eq!(
            Some(tool.description.as_str()),
            old["description"].as_str(),
            "{name}"
        );
        let is_new = |input: &str| NEW_INPUTS.contains(&(name, input));
        let mut inputs = names_of(&tool.input);
        inputs.retain(|input| !is_new(input));
        assert_eq!(inputs, names_of(&old["inputSchema"]), "{name}");
        let hints = tool.note.hints.expect("the marks of the tool");
        for (hint, is) in [
            ("readOnlyHint", hints.read_only),
            ("destructiveHint", hints.destructive),
            ("idempotentHint", hints.idempotent),
            ("openWorldHint", hints.open_world),
        ] {
            let was = old["annotations"][hint].as_bool();
            assert!(
                was.is_none() || was == is,
                "{name} {hint}: {was:?} before, now {is:?}"
            );
        }
    }
}
