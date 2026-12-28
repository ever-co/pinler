// SPDX-License-Identifier: Apache-2.0
//! What the notes of the tools of this build say for a person who works with a model: which record a change is about,
//! and whose words an answer holds. A new tool that says neither is found here.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_api::{compose, document};
use ever_pinler_module_api::{AgentTool, tools_of};
use ever_pinler_plugin_api::decision::{Decision, ShownValue};
use serde_json::{Map, Value};

/// The project is named by the chat itself, so no tool has to.
const PROJECT: &str = "projectId";
/// The module whose tools a chat never gives its model.
const CHAT: &str = "chat";

/// The ids a change cannot show by the name of a record. After a text from outside the chat then leads to the page.
const NAMED_ON_THEIR_PAGE: [(&str, &str, &str); 13] = [
    (
        "add_visibility_comment",
        "subjectId",
        "A comment is about a question or an answer, which two tools read, and the page shows it under what it is about.",
    ),
    (
        "copy_submission_campaign",
        "projectIds",
        "The projects are records of another module, and the page lists them by name.",
    ),
    (
        "copy_templates_from_project",
        "from",
        "The other project is a record of another module, and the page lists the projects by name.",
    ),
    (
        "copy_templates_from_project",
        "templates",
        "The other project is not the one the tools of the list read, and the page lists its templates by name.",
    ),
    (
        "remove_note",
        "noteId",
        "No tool finds a note by its id alone, and the page of the person shows its text.",
    ),
    (
        "retry_content_delivery",
        "deliveryId",
        "No tool finds a delivery by its id alone, and the page of the webhook shows its event and its article.",
    ),
    (
        "set_tool_budget",
        "key",
        "No tool tells the name of a key, because only a signed-in person sees the keys.",
    ),
    (
        "stop_asking_for_template_approval",
        "versions",
        "No tool reads several versions by their ids, and the page of the approval shows the words of each.",
    ),
    (
        "strike_person_source",
        "sourceId",
        "No tool finds a source by its id alone, and the page of the person shows where it is from.",
    ),
    (
        "update_action",
        "verificationRunId",
        "A task and a run are read by two tools, and the page of the task shows the run.",
    ),
    (
        "update_company",
        "belongsTo",
        "One tool reads one company, and the page shows the company it belongs to by its name.",
    ),
    (
        "update_note",
        "noteId",
        "No tool finds a note by its id alone, and the page of the person shows its text.",
    ),
    (
        "update_visibility_prompt",
        "personaId",
        "A question and a persona are read by two tools, and the page of the question shows both.",
    ),
];

/// What a prepared change has beside the members the document lists: it leaves that object open.
const IN_AN_OPEN_OBJECT: [&str; 1] = ["change.registry.name"];

/// Names of members that hold what somebody outside wrote.
const FROM_OUTSIDE: [&str; 20] = [
    "anchor",
    "answers",
    "articles",
    "competitor",
    "competitors",
    "contacts",
    "destination",
    "destinations",
    "excludedCompetitors",
    "findings",
    "host",
    "issues",
    "listings",
    "messages",
    "observations",
    "outlets",
    "pageText",
    "recommendations",
    "replies",
    "snippet",
];

/// Fails with one line for each tool that lacks something.
#[track_caller]
fn nothing_is_missing(missing: &[String]) {
    assert!(missing.is_empty(), "\n{}\n", missing.join("\n"));
}

fn tools() -> Vec<AgentTool> {
    let registry = compose();
    let modules = registry.modules().iter();
    modules
        .flat_map(|module| tools_of(module.as_ref()).0)
        .collect()
}

fn whole_document() -> Value {
    let registry = compose();
    let document = document(registry.modules().iter().map(AsRef::as_ref)).expect("a document");
    serde_json::to_value(document).expect("JSON")
}

fn is_id(schema: &Value) -> bool {
    schema["format"] == "uuid" || schema["items"]["format"] == "uuid"
}

/// The inputs a person sees by the name of their record.
fn named_by(change: &Decision, tools: &[AgentTool]) -> BTreeSet<String> {
    let chosen = change.shows.iter().flat_map(ShownValue::chosen_by);
    let mut named: BTreeSet<String> = chosen.map(str::to_owned).collect();
    let reader = change.read_by.as_ref();
    let reader = reader.and_then(|name| tools.iter().find(|tool| tool.note.name == *name));
    let needed = reader.and_then(|reader| reader.input["required"].as_array());
    let needed = needed.into_iter().flatten().filter_map(Value::as_str);
    named.extend(needed.map(str::to_owned));
    named
}

/// What to do about the ids nobody can name, beside those that are listed with a reason.
fn missing_names(unnamed: &[(String, String)], listed: &[(&str, &str)]) -> Vec<String> {
    let is_listed = |tool: &str, input: &str| listed.contains(&(tool, input));
    let new = unnamed
        .iter()
        .filter(|(tool, input)| !is_listed(tool, input));
    let new = new.map(|(tool, input)| {
        format!("{tool} takes {input}, and nothing says which record that is: give its note `.changes(..)` with the tool that reads the record, or add it to NAMED_ON_THEIR_PAGE with the reason")
    });
    let is_unnamed = |(tool, input): &&(&str, &str)| {
        unnamed.iter().any(|(name, id)| name == tool && id == input)
    };
    let old = listed.iter().filter(|line| !is_unnamed(line));
    let old = old.map(|(tool, input)| {
        format!("{tool} names the record behind {input} now, or is gone: take it out of NAMED_ON_THEIR_PAGE")
    });
    new.chain(old).collect()
}

#[test]
fn a_change_names_the_record_behind_every_id_it_takes() {
    let tools = tools();
    let changes = tools.iter().filter(|tool| {
        tool.hints.read_only != Some(true)
            && tool.note.decision.is_none()
            && tool.module.as_str() != CHAT
    });
    let mut unnamed = Vec::new();
    for tool in changes {
        let named = tool.note.change.as_ref();
        let named = named.map_or_else(BTreeSet::new, |change| named_by(change, &tools));
        let inputs = tool.input["properties"].as_object();
        let ids = inputs
            .into_iter()
            .flatten()
            .filter(|(name, schema)| is_id(schema) && *name != PROJECT && !named.contains(*name));
        unnamed.extend(ids.map(|(name, _)| (tool.note.name.to_string(), name.clone())));
    }
    unnamed.sort();
    let listed = NAMED_ON_THEIR_PAGE.map(|(tool, input, _)| (tool, input));
    nothing_is_missing(&missing_names(&unnamed, &listed));
    for (tool, _, reason) in NAMED_ON_THEIR_PAGE {
        assert!(reason.len() > 40, "{tool} needs a reason");
    }
}

/// The schema of what each tool answers, by its name.
fn answers(document: &Value) -> BTreeMap<&str, &Value> {
    let paths = document["paths"].as_object().expect("paths");
    let operations = paths.values().filter_map(Value::as_object);
    let operations = operations.flat_map(Map::values);
    let named = operations.filter_map(|operation| {
        let name = operation["x-pinler-tool"]["name"].as_str()?;
        let answers = operation["responses"].as_object()?;
        let mut worked = answers.iter().filter(|(code, _)| code.starts_with('2'));
        let answer = worked.find_map(|(_, answer)| {
            let schema = &answer["content"]["application/json"]["schema"];
            (!schema.is_null()).then_some(schema)
        })?;
        Some((name, answer))
    });
    named.collect()
}

/// The schemas a schema stands for: the one it names, and those it is made of or may be.
fn meant<'a>(document: &'a Value, schema: &'a Value) -> Vec<&'a Value> {
    if let Some(name) = schema["$ref"].as_str() {
        let name = name.rsplit('/').next().unwrap_or(name);
        return meant(document, &document["components"]["schemas"][name]);
    }
    let parts = ["allOf", "oneOf", "anyOf"].iter();
    let parts = parts.filter_map(|name| schema[*name].as_array()).flatten();
    let mut meant_by: Vec<&Value> = parts.flat_map(|part| meant(document, part)).collect();
    meant_by.push(schema);
    meant_by
}

/// Whether the answer has a value at this path. An object that names no members may hold any.
fn stands(document: &Value, answer: &Value, path: &str) -> bool {
    let mut found = vec![answer];
    let mut rest = path;
    while !rest.is_empty() {
        let end = rest.find(['.', '[']).unwrap_or(rest.len());
        let (name, after) = rest.split_at(end);
        let schemas = found.into_iter().flat_map(|schema| meant(document, schema));
        let schemas: Vec<&Value> = schemas.collect();
        let is_list = after.starts_with('[');
        if !name.is_empty() {
            let is_open = |schema: &&Value| {
                schema["properties"].is_null()
                    && schema["type"].to_string().contains("object")
                    && schema["allOf"].is_null()
            };
            if schemas.iter().any(is_open) {
                return true;
            }
        }
        found = schemas
            .into_iter()
            .filter_map(|schema| match name {
                "" => Some(schema),
                name => schema["properties"].get(name),
            })
            .collect();
        rest = after.trim_start_matches('.');
        if is_list {
            let schemas = found.into_iter().flat_map(|schema| meant(document, schema));
            found = schemas.filter_map(|schema| schema.get("items")).collect();
            let end = after.find(']').map_or(after.len(), |end| end + 1);
            rest = after[end..].trim_start_matches('.');
        }
    }
    !found.is_empty()
}

#[test]
fn what_a_person_sees_of_a_record_stands_in_the_answer_that_is_read() {
    let document = whole_document();
    let answers = answers(&document);
    let mut looked = 0;
    let mut missing = Vec::new();
    for tool in tools() {
        let shown = [&tool.note.decision, &tool.note.change];
        for decision in shown.into_iter().flatten() {
            let Some(reader) = &decision.read_by else {
                continue;
            };
            let answer = answers.get(reader.as_str()).expect("the answer of a tool");
            let read = decision
                .shows
                .iter()
                .filter(|shown| shown.input().is_none());
            for shown in read {
                let (name, path) = (&tool.note.name, &shown.path);
                if !stands(&document, answer, path) && !IN_AN_OPEN_OBJECT.contains(&path.as_str()) {
                    missing.push(format!(
                        "{name} shows {path}, which {reader} does not answer"
                    ));
                }
                looked += 1;
            }
        }
    }
    nothing_is_missing(&missing);
    assert!(looked > 100, "{looked}");
}

/// Whether a member is a number or a yes, which hold no words.
fn has_no_words(document: &Value, member: &Value) -> bool {
    let plain = ["integer", "number", "boolean", "null"];
    meant(document, member)
        .into_iter()
        .all(|schema| match &schema["type"] {
            Value::String(kind) => plain.contains(&kind.as_str()),
            Value::Array(kinds) => kinds
                .iter()
                .filter_map(Value::as_str)
                .all(|kind| plain.contains(&kind)),
            _ => false,
        })
}

/// Every name of a member in what a tool answers, but for numbers.
fn members<'a>(document: &'a Value, schema: &'a Value, names: &mut BTreeSet<&'a str>, left: u8) {
    if left == 0 {
        return;
    }
    for schema in meant(document, schema) {
        for (name, member) in schema["properties"].as_object().into_iter().flatten() {
            if !has_no_words(document, member) {
                names.insert(name);
            }
            members(document, member, names, left - 1);
        }
        if let Some(entry) = schema.get("items") {
            members(document, entry, names, left - 1);
        }
    }
}

#[test]
fn an_answer_with_words_from_outside_does_not_say_it_has_none() {
    let document = whole_document();
    let answers = answers(&document);
    let mut own = 0;
    let mut missing = Vec::new();
    for tool in tools() {
        if tool.note.may_hold_outside_text() {
            continue;
        }
        own += 1;
        let name = tool.note.name.as_str();
        let mut names = BTreeSet::new();
        if let Some(answer) = answers.get(name) {
            members(&document, answer, &mut names, 6);
        }
        let outside = names.iter().filter(|name| FROM_OUTSIDE.contains(name));
        missing.extend(outside.map(|member| {
            format!("{name} answers {member}, which holds words from outside: take `.no_outside_text()` off its note")
        }));
    }
    nothing_is_missing(&missing);
    assert!(own > 50, "{own}");
}

/// The tools whose work no other tool takes back, by the reason. A new tool that changes something says `.undone_by(..)`
/// or stands here.
const STAYS: [(&str, &[&str]); 8] = [
    (
        "It changes a record and nothing keeps what stood there before.",
        &[
            "change_visibility_comment",
            "mark_visibility_domain",
            "save_business_details",
            "save_buyer_questions",
            "save_content_settings",
            "save_follow_up_settings",
            "save_markets",
            "save_outreach_sender",
            "save_outreach_targeting",
            "save_person_positions",
            "save_person_relations",
            "save_plugin_settings",
            "save_product_profile",
            "save_site_data_brand_terms",
            "save_submission_campaign",
            "save_visibility_brand",
            "save_visibility_engines",
            "set_alert_rule_state",
            "set_company_tags",
            "set_people_search",
            "set_person_tags",
            "set_tool_budget",
            "set_visibility_source_kind",
            "submit_pitch_draft",
            "switch_module",
            "switch_plugin",
            "update_action",
            "update_company",
            "update_content_headline",
            "update_content_site",
            "update_content_webhook",
            "update_note",
            "update_outreach_thread",
            "update_people_field",
            "update_people_tag",
            "update_person",
            "update_pitch",
            "update_press_release",
            "update_prospect",
            "update_provider_settings",
            "update_saved_view",
            "update_schedule",
            "update_submission_draft",
            "update_template",
            "update_visibility_prompt",
            "write_pitch",
        ],
    ),
    (
        "It makes a record or takes the place of an older one, and its answer does not say which of the two it did.",
        &[
            "choose_submission_plan",
            "connect_site_data",
            "save_persona",
            "save_visibility_company",
            "set_own_tools",
            "set_tool_connection",
        ],
    ),
    (
        "It takes something away for good or puts it aside, and no tool brings it back as it was.",
        &[
            "decline_content_headline",
            "delete_crawl",
            "delete_outreach_reply",
            "delete_template",
            "disable_listing_badge",
            "discard_template_text",
            "disconnect_github",
            "disconnect_plugin",
            "disconnect_plugin_account",
            "disconnect_provider",
            "disconnect_site_data",
            "merge_visibility_companies",
            "remove_content_webhook",
            "remove_destination_proposal",
            "remove_local_listing",
            "remove_note",
            "remove_old_template_versions",
            "remove_own_tools",
            "remove_people_field",
            "remove_people_tag",
            "remove_press_pickup",
            "remove_tool_connection",
            "remove_visibility_comment",
            "remove_visibility_company",
            "remove_visibility_import",
            "revoke_agency_invitation",
            "revoke_agency_share",
            "revoke_submission_report_share",
            "skip_pitch",
            "skip_submission",
            "stop_asking_for_template_approval",
            "stop_crawl",
            "strike_person_source",
            "undo_merge",
            "withdraw_agency_approval",
            "withdraw_submission",
            "withdraw_template_approval",
        ],
    ),
    (
        "Its answer is the whole list or several records, so nothing says which of them this call made.",
        &[
            "add_content_headlines",
            "add_local_listing",
            "add_person_source",
            "add_press_pickup",
            "add_visibility_prompts",
            "apply_research_pack",
            "copy_submission_campaign",
            "copy_templates_from_project",
            "import_prospects",
            "propose_destination",
            "record_outreach_reply",
            "refresh_prospects",
            "save_company_facts",
            "save_person_facts",
            "send_search_opportunities",
            "suggest_content_headlines",
            "track_buyer_questions",
        ],
    ),
    (
        "No tool of today removes what it makes.",
        &[
            "add_company",
            "add_person",
            "create_agency_report",
            "create_brief",
            "create_project",
            "estimate_research",
            "save_keyword_rank_watch",
            "save_watch",
            "start_visibility_setup",
            "submit_article_draft",
            "suggest_submission_summary",
            "suggest_visibility_prompts",
            "translate_visibility_prompt",
        ],
    ),
    (
        "It asks or reads outside, and what came back and what it cost stays.",
        &[
            "add_visibility_import",
            "check_cited_page",
            "check_local_listings",
            "check_placement",
            "check_press_pickups",
            "check_prospect",
            "check_provider",
            "check_site_ownership",
            "check_submission",
            "check_submission_link_back",
            "check_tool_connection",
            "inspect_pages",
            "refresh_prospect_contacts",
            "refresh_repository_facts",
            "refresh_submission",
            "retry_alert_delivery",
            "retry_content_delivery",
            "run_job",
            "run_recipe",
            "run_research",
            "run_tool",
            "run_visibility_now",
            "run_watch",
            "start_site_data_import",
            "try_template_links",
            "write_article_tool",
            "write_content_article",
        ],
    ),
    (
        "It keeps the word of a person or what they did, and only they take that back.",
        &[
            "approve_agency_source",
            "approve_campaign_targets",
            "approve_content_article",
            "approve_pitch",
            "approve_pitches",
            "approve_press_release",
            "approve_submission",
            "approve_template",
            "decide_campaign_target",
            "keep_apart",
            "mark_research_alert_read",
            "publish_content_article",
            "record_pitch_sent",
            "record_submission_result",
            "unpublish_content_article",
        ],
    ),
    (
        "Taking it back would reach further than the call did, such as to a site that was on the list before.",
        &[
            "add_do_not_write",
            "block_domains",
            "redirect_outreach_thread",
            "unblock_domains",
        ],
    ),
];

/// What to do about the tools whose work no other tool takes back, beside those that are listed with a reason.
fn missing_reasons(stays: &[&str], undone: &[&str], listed: &[&str]) -> Vec<String> {
    let new = stays.iter().filter(|tool| !listed.contains(tool));
    let new = new.map(|tool| {
        format!("{tool} changes something and does not say how that is taken back: give its note `.undone_by(..)`, or add it to STAYS under the reason why its work stays")
    });
    let mut seen = BTreeSet::new();
    let old = listed.iter().filter_map(|tool| {
        if !seen.insert(tool) {
            return Some(format!(
                "{tool} stands in STAYS twice: one reason is enough"
            ));
        }
        if undone.contains(tool) {
            return Some(format!(
                "{tool} says `.undone_by(..)` now: take it out of STAYS"
            ));
        }
        let is_gone = !stays.contains(tool);
        is_gone.then(|| format!("{tool} is no tool that changes something: take it out of STAYS"))
    });
    new.chain(old).collect()
}

#[test]
fn a_tool_without_its_notes_is_told_what_it_lacks() {
    let unnamed = ["add_note", "strike_source"].map(|tool| (tool.to_owned(), "id".to_owned()));
    let told = missing_names(&unnamed, &[("strike_source", "id"), ("move_note", "id")]);
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[0].starts_with("add_note takes id, "), "{}", told[0]);
    assert!(told[0].contains("`.changes(..)`"), "{}", told[0]);
    assert!(told[1].starts_with("move_note names "), "{}", told[1]);

    let listed = ["remove_note", "remove_note", "pause", "gone"];
    let told = missing_reasons(&["add_note", "remove_note"], &["pause"], &listed);
    let begins = [
        "add_note changes something and does not say how that is taken back: give its note `.undone_by(..)`",
        "remove_note stands in STAYS twice",
        "pause says `.undone_by(..)` now",
        "gone is no tool that changes something",
    ];
    assert_eq!(told.len(), begins.len(), "{told:?}");
    for (told, begins) in told.iter().zip(begins) {
        assert!(told.starts_with(begins), "{told}");
    }
}

#[test]
fn every_tool_that_changes_something_says_how_it_is_taken_back_or_why_it_stays() {
    let tools = tools();
    let changes = tools
        .iter()
        .filter(|tool| tool.hints.read_only != Some(true) && tool.module.as_str() != CHAT);
    let (undone, stays): (Vec<_>, Vec<_>) = changes.partition(|tool| tool.note.undone_by.is_some());
    let names = |tools: &[&AgentTool]| -> Vec<String> {
        let names = tools.iter().map(|tool| tool.note.name.to_string());
        names.collect()
    };
    let (undone, stays) = (names(&undone), names(&stays));
    let undone: Vec<&str> = undone.iter().map(String::as_str).collect();
    let stays: Vec<&str> = stays.iter().map(String::as_str).collect();
    let listed = STAYS.iter().flat_map(|(_, tools)| *tools).copied();
    let listed: Vec<&str> = listed.collect();
    nothing_is_missing(&missing_reasons(&stays, &undone, &listed));
    assert!(undone.len() > 20, "{}", undone.len());
}
