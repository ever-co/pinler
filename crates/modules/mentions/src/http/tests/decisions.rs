// SPDX-License-Identifier: Apache-2.0
//! What a person sees before they say yes to a tool that stands for their word, from what the module really answers.

use ever_pinler_module_api::tools_of;
use ever_pinler_plugin_api::decision::Decision;
use serde_json::{Value, json};

use super::pitches::{BODY, LISTED, id_of, prepare, sender, sites, write};
use crate::MentionsModule;
use crate::tables::kinds::ProspectState;

/// Every tool of the module that stands for the word of a person.
const OF_A_PERSON: [&str; 4] = [
    "approve_pitch",
    "approve_pitches",
    "record_pitch_sent",
    "unblock_domains",
];

fn decision(tool: &str) -> Decision {
    let (tools, _) = tools_of(&MentionsModule);
    let mut found = tools
        .into_iter()
        .filter(|one| one.note.name.as_str() == tool);
    let tool = found.next().expect("the tool");
    tool.note.decision.expect("a decision of a person")
}

fn seen(tool: &str, input: &Value, answer: Option<&Value>) -> Vec<(String, Vec<String>)> {
    let seen = decision(tool).seen(input, answer).into_iter();
    seen.map(|seen| (seen.label, seen.values)).collect()
}

fn value<'a>(seen: &'a [(String, Vec<String>)], label: &str) -> &'a [String] {
    let found = seen.iter().find(|(name, _)| name == label);
    found.map_or(&[], |(_, values)| values)
}

#[test]
fn every_tool_that_stands_for_the_word_of_a_person_carries_the_mark() {
    let (tools, problems) = tools_of(&MentionsModule);
    assert_eq!(problems, Vec::<String>::new());
    let marked = tools.iter().filter(|tool| tool.note.decision.is_some());
    let mut marked: Vec<&str> = marked.map(|tool| tool.note.name.as_str()).collect();
    marked.sort_unstable();
    assert_eq!(marked, OF_A_PERSON);
}

#[tokio::test]
async fn a_message_is_seen_whole_before_it_is_approved_or_recorded() {
    let mut world = sites().await;
    sender(&world).await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let pitch = prepare(&world, &page).await;
    let pitch = write(&world, &pitch, BODY).await;
    let pitch = world.get(&format!("pitches/{}", id_of(&pitch))).await;
    let version = json!({ "contentHash": pitch["contentHash"] });
    let words = |member: &str| pitch[member].as_str().unwrap_or_default().to_owned();

    let approves = seen("approve_pitch", &version, Some(&pitch));
    assert_eq!(value(&approves, "For the page"), [LISTED]);
    assert_eq!(value(&approves, "Subject"), [words("subject")]);
    assert_eq!(value(&approves, "Message"), [BODY]);
    assert_eq!(value(&approves, "Footer"), [words("footer")]);
    assert_eq!(value(&approves, "Proposed page"), [words("targetUrl")]);
    let recipient = pitch["recipient"].as_str().into_iter();
    let recipient: Vec<&str> = recipient.collect();
    assert_eq!(value(&approves, "Recipient"), recipient);
    let checks = pitch["checks"].as_array().cloned().unwrap_or_default();
    assert_eq!(value(&approves, "Checks").len(), checks.len());

    let input =
        json!({ "contentHash": pitch["contentHash"], "via": "agent", "note": "From my mail" });
    let records = seen("record_pitch_sent", &input, Some(&pitch));
    assert_eq!(value(&records, "Message"), [BODY]);
    assert_eq!(value(&records, "Sent with"), ["agent"]);
    assert_eq!(value(&records, "Note"), ["From my mail"]);

    for tool in ["approve_pitch", "record_pitch_sent"] {
        let decision = decision(tool);
        assert!(decision.is_of_version(&version, Some(&pitch)), "{tool}");
        let other = json!({ "contentHash": "0".repeat(64) });
        assert!(!decision.is_of_version(&other, Some(&pitch)), "{tool}");
    }
}

#[test]
fn every_site_is_seen_before_its_block_is_lifted() {
    let sites = json!({ "domains": ["old.example.net", "example.org"] });
    let shown = seen("unblock_domains", &sites, None);
    let sites = ["old.example.net", "example.org"].map(str::to_owned);
    assert_eq!(shown, [("Sites".to_owned(), sites.to_vec())]);
}

/// The chat asks nobody when it has nothing to show, so a model cannot hide a message behind words of its own.
#[test]
fn several_messages_show_nothing_so_the_chat_leads_to_their_page() {
    let named = json!({ "pitches": [
        { "pitchId": "the drafts you just read", "contentHash": "0".repeat(64) },
        { "pitchId": "0190f0a0-0000-7000-8000-000000000001", "contentHash": "1".repeat(64) },
    ] });
    let shown = seen("approve_pitches", &named, None);
    assert_eq!(shown, Vec::<(String, Vec<String>)>::new());
}
