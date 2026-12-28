// SPDX-License-Identifier: Apache-2.0
//! A step that stands for the word of a person, such as an approval: the model may ask for it, and only the person's yes
//! runs it.

use axum::http::{Method, StatusCode};
use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::ToolHints;
use serde_json::{Value, json};

use super::fakes::{FakeTools, Said, call};
use super::{Chat, PROJECT, chat, steps_of};

const ENTRY: &str = "0190f0a0-0000-7000-8000-000000000003";
const LINE: &str = "- [Pg Bridge](https://github.com/example-org/pg-bridge) - Reads replicas.";
const WORDS: &str = "Approves this entry exactly as it stands here.";

fn entry(line: &str, state: &str) -> Value {
    json!({
        "destination": { "name": "Awesome Databases" },
        "change": { "entry": line },
        "contentHash": "0f",
        "state": state,
    })
}

/// The tools of the module `submissions` as the server offers them: approving stays inside Pinler and destroys nothing,
/// so only its own mark makes it wait.
fn submissions() -> FakeTools {
    let inside = ToolHints::writes().destructive(false).idempotent(true);
    let decision = Decision::new(WORDS)
        .read_by(ToolName::from_static("get_submission"))
        .shows("Destination", "destination.name")
        .shows("Entry", "change.entry")
        .version("contentHash");
    FakeTools::default()
        .with("submissions", "get_submission", ToolHints::reads())
        .with(
            "submissions",
            "approve_submission",
            inside.open_world(false),
        )
        .decided("approve_submission", decision)
        .answers("get_submission", entry(LINE, "draft"))
        .answers("approve_submission", entry(LINE, "approved"))
}

fn input() -> Value {
    json!({ "projectId": PROJECT, "submissionId": ENTRY, "contentHash": "0f" })
}

/// A chat whose model asks to approve the entry at once.
async fn asked(tools: FakeTools) -> (Chat, String, Value) {
    asked_with(tools, input()).await
}

async fn asked_with(tools: FakeTools, input: Value) -> (Chat, String, Value) {
    let script = vec![
        Said::Calls("", vec![call("c1", "approve_submission", input)]),
        Said::Words("Here is where it stands."),
    ];
    let chat = chat(script, tools).await;
    let id = chat.begin().await;
    let question = json!({ "text": "Get my entry ready" });
    let (status, turn) = chat.ask(&id, question).await;
    assert_eq!(status, StatusCode::OK, "{turn}");
    (chat, id, turn)
}

impl Chat {
    async fn say(&self, id: &str, turn: &Value, run: bool) -> Value {
        let steps = steps_of(turn);
        let step = steps[0]["id"].as_str().expect("a step id");
        let uri = format!("/v1/chats/{id}/steps/{step}");
        let body = json!({ "run": run });
        let (status, decided) = self.call(Method::POST, &uri, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{decided}");
        decided
    }

    /// The inputs the entry was approved with.
    fn approvals(&self) -> Vec<Value> {
        let called = self.tools.called().into_iter();
        let approvals = called.filter(|(name, _)| name == "approve_submission");
        approvals.map(|(_, input)| Value::Object(input)).collect()
    }
}

#[tokio::test]
async fn an_approval_the_model_asks_for_waits_with_what_it_approves_until_the_person_says_yes() {
    let (chat, id, turn) = asked(submissions()).await;
    assert_eq!(turn["messages"][1]["state"], "waiting", "{turn}");
    let steps = steps_of(&turn);
    assert_eq!(steps[0]["tool"], "approve_submission");
    assert_eq!(steps[0]["state"], "waiting");
    let shown = json!({
        "words": WORDS,
        "shows": [
            { "label": "Destination", "values": ["Awesome Databases"] },
            { "label": "Entry", "values": [LINE] },
        ],
    });
    assert_eq!(steps[0]["decision"], shown);
    let page = format!("/projects/{PROJECT}/submissions");
    assert_eq!(
        steps[0]["links"][0]["href"],
        page.as_str(),
        "the whole entry"
    );
    assert_eq!(
        chat.approvals(),
        Vec::<Value>::new(),
        "the entry is unapproved"
    );

    let decided = chat.say(&id, &turn, true).await;
    let steps = steps_of(&decided);
    assert_eq!(steps[0]["state"], "done", "{decided}");
    let result = steps[0]["result"].as_str().unwrap_or_default();
    assert!(result.contains("\"state\":\"approved\""), "{result}");
    assert_eq!(
        steps[0]["decision"], shown,
        "the chat keeps what was approved"
    );
    assert_eq!(chat.approvals(), [input()]);
}

#[tokio::test]
async fn a_no_leaves_the_entry_unapproved() {
    let (chat, id, turn) = asked(submissions()).await;
    let decided = chat.say(&id, &turn, false).await;
    assert_eq!(steps_of(&decided)[0]["state"], "skipped");
    assert_eq!(chat.approvals(), Vec::<Value>::new());
}

#[tokio::test]
async fn a_yes_covers_only_what_the_person_saw() {
    let (chat, id, turn) = asked(submissions()).await;
    let other = "- [Pg Bridge](https://elsewhere.example.com) - Something else.";
    chat.tools
        .now_answers("get_submission", entry(other, "draft"));
    let decided = chat.say(&id, &turn, true).await;
    let steps = steps_of(&decided);
    assert_eq!(steps[0]["state"], "failed", "{decided}");
    let sentence = "This changed after it was shown, so nothing was done. Ask for it again to see it as it is now.";
    assert_eq!(steps[0]["result"], sentence);
    assert_eq!(chat.approvals(), Vec::<Value>::new());
}

#[tokio::test]
async fn a_yes_covers_only_the_version_whose_hash_the_approval_carries() {
    let sentence = "This is not the version that stands there now, so nothing was done. Read it again and ask for it as it is now.";
    let mut other = entry(LINE, "draft");
    other["contentHash"] = json!("1a");

    let (chat, id, turn) = asked(submissions()).await;
    assert_eq!(steps_of(&turn)[0]["state"], "waiting", "{turn}");
    chat.tools.now_answers("get_submission", other.clone());
    let decided = chat.say(&id, &turn, true).await;
    let steps = steps_of(&decided);
    assert_eq!(steps[0]["state"], "failed", "all that is shown is the same");
    assert_eq!(steps[0]["result"], sentence);
    assert_eq!(chat.approvals(), Vec::<Value>::new());

    let already = submissions();
    already.now_answers("get_submission", other);
    let (chat, _, turn) = asked(already).await;
    let steps = steps_of(&turn);
    assert_eq!(steps[0]["state"], "failed", "nobody is asked: {turn}");
    assert_eq!(steps[0]["result"], sentence);
    assert_eq!(chat.approvals(), Vec::<Value>::new());
}

#[tokio::test]
async fn a_decision_nothing_reads_waits_with_a_name_and_is_refused_with_the_link_for_an_id() {
    let unread = |path: &str| {
        let decision = Decision::new(WORDS).shows("Entry", path);
        FakeTools::default()
            .with("submissions", "approve_submission", ToolHints::writes())
            .decided("approve_submission", decision)
    };
    let page = format!("/projects/{PROJECT}/submissions");
    let refusal = "Pinler can show no more than an id for this step, so nobody was asked. A person decides it on its page.";
    let (chat, _, turn) = asked(unread("input.submissionId")).await;
    let steps = steps_of(&turn);
    assert_eq!(steps[0]["state"], "failed", "{turn}");
    assert_eq!(steps[0]["result"], refusal);
    assert_eq!(steps[0]["links"][0]["href"], page.as_str());
    assert_eq!(chat.approvals(), Vec::<Value>::new());

    let named = unread("input.title");
    let mut input = input();
    input["title"] = json!("Pg Bridge for Awesome Databases");
    let (_, _, turn) = asked_with(named, input).await;
    let steps = steps_of(&turn);
    assert_eq!(steps[0]["state"], "waiting", "{turn}");
    let shown = &steps[0]["decision"]["shows"][0]["values"][0];
    assert_eq!(shown, "Pg Bridge for Awesome Databases");
}

#[tokio::test]
async fn nobody_is_asked_to_approve_what_cannot_be_shown() {
    let unread = submissions();
    unread.now_answers(
        "get_submission",
        json!({ "destination": null, "change": {}, "contentHash": "0f" }),
    );
    let decision = Decision::new(WORDS)
        .read_by(ToolName::from_static("get_submission"))
        .shows("Entry", "change.entry");
    let without_reader = FakeTools::default()
        .with("submissions", "approve_submission", ToolHints::writes())
        .decided("approve_submission", decision);
    let unread_record = "Pinler could not read what this step is about, so nobody was asked. A person can look for it on its page.";
    let unseen = "Pinler cannot show what this step decides, so nobody was asked.";
    for (tools, sentence) in [(unread, unread_record), (without_reader, unseen)] {
        let (chat, _, turn) = asked(tools).await;
        let steps = steps_of(&turn);
        assert_eq!(steps[0]["state"], "failed", "{turn}");
        assert_eq!(steps[0]["result"], sentence);
        assert_eq!(turn["messages"][1]["state"], "done", "the model hears it");
        assert_eq!(chat.approvals(), Vec::<Value>::new());
    }
}
