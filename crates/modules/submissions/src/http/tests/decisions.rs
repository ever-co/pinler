// SPDX-License-Identifier: Apache-2.0
//! What a person sees before they say yes to a tool that stands for their word, from what the module really answers.

use axum::http::Method;
use ever_pinler_core::principal::Workspace;
use ever_pinler_module_api::tools_of;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::check::LIST_ID;
use super::press::Press;
use super::{Server, server, the_profile};
use crate::SubmissionsModule;

/// Every tool of the module that stands for the word of a person.
const OF_A_PERSON: [&str; 7] = [
    "approve_campaign_targets",
    "approve_press_release",
    "approve_submission",
    "decide_campaign_target",
    "enable_listing_badge",
    "record_submission_result",
    "share_submission_report",
];

fn decision(tool: &str) -> Decision {
    let (tools, _) = tools_of(&SubmissionsModule);
    let mut found = tools
        .into_iter()
        .filter(|one| one.note.name.as_str() == tool);
    let tool = found.next().expect("the tool");
    tool.note.decision.expect("a decision of a person")
}

struct Asked {
    server: Server,
    acme: Workspace,
    project: ProjectId,
}

impl Asked {
    /// An address of the project.
    fn of_project(&self, rest: &str) -> String {
        format!("/v1/projects/{}{rest}", self.project.uuid())
    }

    async fn ok(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let caller = operator_of(&self.acme);
        let (status, answer) = self.server.send(&caller, method, path, body).await;
        assert!(status.is_success(), "{path} {status}: {answer}");
        answer
    }

    /// What the person sees before their yes to this tool.
    async fn seen(&self, tool: &str, read: &str, input: Value) -> Vec<(String, Vec<String>)> {
        let answer = self.ok(Method::GET, read, None).await;
        let seen = decision(tool).seen(&input, Some(&answer));
        seen.into_iter()
            .map(|seen| (seen.label, seen.values))
            .collect()
    }
}

fn labels(seen: &[(String, Vec<String>)]) -> Vec<&str> {
    seen.iter().map(|(label, _)| label.as_str()).collect()
}

fn value<'a>(seen: &'a [(String, Vec<String>)], label: &str) -> &'a [String] {
    let found = seen.iter().find(|(name, _)| name == label);
    found.map_or(&[], |(_, values)| values)
}

async fn ready() -> Asked {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let project = server.project(&acme);
    let asked = Asked {
        server,
        acme,
        project,
    };
    let profile = asked.of_project("/profile");
    asked.ok(Method::PUT, &profile, Some(the_profile())).await;
    asked
}

#[test]
fn every_tool_that_stands_for_the_word_of_a_person_carries_the_mark() {
    let (tools, problems) = tools_of(&SubmissionsModule);
    assert_eq!(problems, Vec::<String>::new());
    let marked = tools.iter().filter(|tool| tool.note.decision.is_some());
    let mut marked: Vec<&str> = marked.map(|tool| tool.note.name.as_str()).collect();
    marked.sort_unstable();
    assert_eq!(marked, OF_A_PERSON);
}

#[tokio::test]
async fn an_entry_is_seen_with_its_destination_and_every_text_that_would_be_sent() {
    let asked = ready().await;
    let body = json!({ "destinationId": LIST_ID, "section": "Relational" });
    let entries = asked.of_project("/submissions");
    let draft = asked.ok(Method::POST, &entries, Some(body)).await;
    let read = format!("{entries}/{}", draft["id"].as_str().unwrap_or_default());
    let seen = asked.seen("approve_submission", &read, json!({})).await;
    let of_the_entry = [
        "Destination",
        "Page of the destination",
        "Entry",
        "Pull request",
        "Text of the pull request",
    ];
    assert_eq!(labels(&seen), of_the_entry);
    assert_eq!(value(&seen, "Destination"), ["Awesome Databases"]);
    let entry = draft["change"]["entry"].as_str().unwrap_or_default();
    assert_eq!(value(&seen, "Entry"), [entry]);

    let address = "https://github.com/example-org/awesome-databases/pull/12";
    let seen = asked
        .seen("record_submission_result", &read, json!({ "url": address }))
        .await;
    let result = ["State until now", "New address"];
    assert_eq!(labels(&seen), [&of_the_entry[..], &result].concat());
    assert_eq!(value(&seen, "Destination"), ["Awesome Databases"]);
    assert_eq!(value(&seen, "Entry"), [entry], "which entry it is");
    assert_eq!(value(&seen, "State until now"), ["draft"]);
    assert_eq!(value(&seen, "New address"), [address]);

    let hash = json!({ "contentHash": draft["contentHash"] });
    let approves = decision("approve_submission");
    assert!(approves.is_of_version(&hash, Some(&draft)));
    let other = json!({ "contentHash": "0".repeat(64) });
    assert!(!approves.is_of_version(&other, Some(&draft)));
}

#[tokio::test]
async fn a_campaign_shows_the_destinations_a_yes_approves() {
    let asked = ready().await;
    let campaign = asked.of_project("/submission-campaign");
    let pace = json!({ "paceCount": 2, "pacePer": "day" });
    let saved = asked.ok(Method::PUT, &campaign, Some(pace)).await;
    let targets = saved["targets"].as_array().cloned().unwrap_or_default();
    assert!(!targets.is_empty(), "{saved}");
    let names: Vec<&str> = targets
        .iter()
        .filter_map(|target| target["destination"]["name"].as_str())
        .collect();
    let approve_all = "approve_campaign_targets";
    let seen = asked.seen(approve_all, &campaign, json!({})).await;
    assert_eq!(labels(&seen), ["Destinations"]);
    assert_eq!(value(&seen, "Destinations"), names);

    let input = json!({ "destinationId": LIST_ID, "decision": "drop" });
    let read = format!("/v1/destinations/lookup?id={LIST_ID}");
    let seen = asked.seen("decide_campaign_target", &read, input).await;
    assert_eq!(value(&seen, "Destination"), ["Awesome Databases"]);
    assert_eq!(value(&seen, "Decision"), ["drop"]);

    let all = format!("{campaign}/approve-all");
    asked.ok(Method::POST, &all, None).await;
    let seen = asked.seen(approve_all, &campaign, json!({})).await;
    assert!(seen.is_empty(), "nothing is proposed any more: {seen:?}");
}

#[tokio::test]
async fn a_release_a_report_and_a_badge_show_what_goes_out() {
    let asked = ready().await;
    let press = Press {
        server: &asked.server,
        workspace: &asked.acme,
        project: asked.project,
    };
    let release = press.approved().await;
    let id = release["id"].as_str().unwrap_or_default();
    let read = asked.of_project(&format!("/press-releases/{id}"));
    let seen = asked.seen("approve_press_release", &read, json!({})).await;
    assert_eq!(value(&seen, "Headline"), ["Pg Bridge 2.0 reads replicas"]);
    let announcement = release["body"].as_str().unwrap_or_default();
    assert_eq!(value(&seen, "Announcement"), [announcement]);
    let quote = "We moved every report to a replica in a day.";
    assert_eq!(value(&seen, "Quotes"), [quote]);
    assert_eq!(value(&seen, "Quoted people"), ["Dana Ortiz"]);
    let hash = json!({ "contentHash": release["contentHash"] });
    assert!(decision("approve_press_release").is_of_version(&hash, Some(&release)));

    let profile = asked.of_project("/profile");
    let hours = json!({ "hours": 72 });
    let seen = asked.seen("share_submission_report", &profile, hours).await;
    assert_eq!(labels(&seen), ["Product", "Hours"]);
    let seen = asked
        .seen("enable_listing_badge", &profile, json!({}))
        .await;
    assert_eq!(labels(&seen), ["Product"]);
}
