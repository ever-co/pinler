// SPDX-License-Identifier: Apache-2.0
//! What the note of a tool says takes its work back, sent the way the note says it.

use ever_pinler_module_api::{AgentTool, tools_of};
use ever_pinler_turns_api::HowClosed;
use serde_json::Map;
use time::Duration;

use super::approval::read;
use super::texts::{save, saved_versions, words};
use super::*;

const WRITTEN_SINCE: &str = "Somebody changed this template since it was made, so it stays. Delete it in the list if nobody needs it.";

fn tool(name: &str) -> AgentTool {
    let (tools, _) = tools_of(&TemplatesModule);
    let found = tools
        .into_iter()
        .find(|tool| tool.note.name.as_str() == name);
    found.unwrap_or_else(|| unreachable!("no tool {name}"))
}

/// The input of a tool for the project of the bench.
fn input(bench: &Bench, members: &Value) -> Map<String, Value> {
    let mut input = members.as_object().expect("an object").clone();
    input.insert("projectId".to_owned(), json!(bench.project.uuid()));
    input
}

/// Sends the request a tool makes of its input.
async fn run(bench: &Bench, tool: &AgentTool, input: &Map<String, Value>) -> (StatusCode, Value) {
    let operation = tool.operation.as_ref().expect("an operation");
    let mut path = operation.path.clone();
    let mut query = Vec::new();
    let mut body = Map::new();
    for (name, value) in input {
        let place = tool.places[name].as_str().split_once('.');
        let (part, member) = place.expect("a place in the request");
        let written = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        match part {
            "path" => path = path.replace(&format!("{{{member}}}"), &written),
            "query" => query.push(format!("{member}={written}")),
            _ => _ = body.insert(member.to_owned(), value.clone()),
        }
    }
    let request = Request::builder()
        .method(operation.method.clone())
        .uri(format!("{path}?{}", query.join("&")))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(Value::Object(body).to_string()));
    let request = request.expect("a request");
    let answer = bench
        .host
        .send(&TemplatesModule, Some(&bench.writer), request);
    answer_of(answer.await).await
}

/// A call of a tool that worked, and its answer.
struct Done {
    tool: AgentTool,
    input: Map<String, Value>,
    answer: Value,
}

impl Done {
    async fn new(bench: &Bench, name: &str, members: Value) -> Self {
        let (tool, input) = (tool(name), input(bench, &members));
        let (status, answer) = run(bench, &tool, &input).await;
        assert!(status.is_success(), "{name}: {status}: {answer}");
        Self {
            tool,
            input,
            answer,
        }
    }

    /// Takes the call back. Nothing: the answer says that there is nothing to take back.
    async fn undone(&self, bench: &Bench) -> Option<(StatusCode, Value)> {
        let undo = self.tool.note.undone_by.as_ref().expect("a way back");
        let by = tool(undo.tool.as_str());
        let takes = |name: &str| by.places.contains_key(name);
        let input = undo.input(takes, &self.input, &self.answer)?;
        Some(run(bench, &by, &input).await)
    }
}

#[tokio::test]
async fn taking_a_copy_back_deletes_the_copy_and_never_the_original() {
    let bench = Bench::new().await;
    let original = bench.template("Launch").await;
    bench.write(&original, "We are live").await;
    let before = bench.done(Method::GET, "", None).await;
    let call = json!({ "templateId": original["id"], "name": "Relaunch" });
    let copy = Done::new(&bench, "copy_template", call).await;
    assert_eq!(bench.names("").await.len(), 2);
    let undone = copy.undone(&bench).await.expect("a copy");
    assert_eq!(undone.0, StatusCode::NO_CONTENT, "{}", undone.1);
    assert_eq!(bench.done(Method::GET, "", None).await, before);
}

#[tokio::test]
async fn a_new_template_goes_again_until_somebody_works_on_it() {
    let bench = Bench::new().await;
    let new_one = |name: &'static str| {
        let call = json!({ "name": name, "kind": "e-mail" });
        Done::new(&bench, "create_template", call)
    };
    let made = new_one("Spring").await;
    let undone = made.undone(&bench).await.expect("a template");
    assert_eq!(undone.0, StatusCode::NO_CONTENT, "{}", undone.1);
    assert_eq!(bench.names("").await, Vec::<String>::new());

    let steps = [
        (
            "written",
            Method::PUT,
            "/texts/de",
            save(1, &words("Hello")),
        ),
        (
            "translated",
            Method::PUT,
            "/texts/fr",
            save(0, &words("Salut")),
        ),
        (
            "renamed",
            Method::PATCH,
            "",
            Some(json!({ "revision": 1, "goal": "launch" })),
        ),
    ];
    for (name, method, path, body) in steps {
        let made = new_one(name).await;
        bench.host.clock().advance(Duration::minutes(1));
        let path = format!("/{}{path}", id_of(&made.answer));
        bench.done(method, &path, body).await;
        let (status, refused) = made.undone(&bench).await.expect("a template");
        assert_eq!(status, StatusCode::CONFLICT, "{name}");
        assert_eq!(refused["code"], "changed_since", "{name}");
        assert_eq!(refused["message"], WRITTEN_SINCE);
    }
    assert_eq!(bench.names("").await.len(), 3, "all of them stay");
}

/// Nobody has to write in a copy before a version of it is saved, so the version alone keeps it.
#[tokio::test]
async fn a_copy_that_waits_for_a_yes_stays() {
    let bench = Bench::new().await;
    let original = bench.template("Launch").await;
    let german = format!("/{}/texts/de", id_of(&original));
    let text = save(1, &words("We are live"));
    bench.done(Method::PUT, &german, text).await;
    let call = json!({ "templateId": original["id"] });
    let copy = Done::new(&bench, "copy_template", call).await;
    let versions = format!("/{}/versions", id_of(&copy.answer));
    bench.done(Method::POST, &versions, None).await;
    let (status, refused) = copy.undone(&bench).await.expect("a copy");
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(bench.names("").await.len(), 2);
}

#[tokio::test]
async fn only_the_templates_a_call_moved_are_moved_back() {
    let bench = Bench::new().await;
    let winter = bench.template("Winter").await;
    let spring = bench.template("Spring").await;
    let both = json!({ "templates": [winter["id"], spring["id"]] });
    let only_winter = json!({ "templates": [winter["id"]] });
    Done::new(&bench, "archive_templates", only_winter).await;

    let archived = Done::new(&bench, "archive_templates", both.clone()).await;
    assert_eq!(archived.answer["changed"], json!([spring["id"]]));
    let again = Done::new(&bench, "archive_templates", both.clone()).await;
    assert_eq!(again.answer["changed"], json!([]));
    assert_eq!(again.undone(&bench).await, None, "it moved nothing");
    let (status, _) = archived.undone(&bench).await.expect("a template");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bench.names("").await, ["Spring"]);

    let restored = Done::new(&bench, "restore_templates", both).await;
    assert_eq!(restored.answer["changed"], json!([winter["id"]]));
    restored.undone(&bench).await.expect("a template");
    assert_eq!(bench.names("").await, ["Spring"]);
    assert_eq!(bench.names("?view=archived").await, ["Winter"]);
}

#[tokio::test]
async fn words_that_were_replaced_come_back_as_long_as_they_were_kept() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let save = |revision: i32, subject: &str, keep: bool| {
        let call = json!({
            "templateId": template["id"],
            "language": "de",
            "revision": revision,
            "words": words(subject),
            "keepOther": keep,
        });
        Done::new(&bench, "save_template_text", call)
    };
    let german = format!("/{}/texts/de", id_of(&template));
    let first = save(1, "One", true).await;
    assert_eq!(first.answer["keptVersionId"], Value::Null);
    assert_eq!(first.undone(&bench).await, None, "it replaced no words");

    let second = save(2, "Two", true).await;
    let versions = saved_versions(&bench, &template).await;
    assert_eq!(second.answer["keptVersionId"], json!(versions[0].id));
    assert_eq!(second.answer["revision"], 3);
    let (status, back) = second.undone(&bench).await.expect("a version");
    assert_eq!(status, StatusCode::OK, "{back}");
    let now = bench.done(Method::GET, &german, None).await;
    assert_eq!(now["words"], words("One"));

    let third = save(4, "Three", false).await;
    assert_eq!(third.undone(&bench).await, None, "nobody kept them");
    let call = json!({
        "templateId": template["id"],
        "versionId": versions[0].id,
        "revision": 5,
    });
    let reused = Done::new(&bench, "reuse_template_version", call).await;
    assert_eq!(reused.answer["words"], words("One"));
    let (status, back) = reused.undone(&bench).await.expect("a version");
    assert_eq!(status, StatusCode::OK, "{back}");
    let now = bench.done(Method::GET, &german, None).await;
    assert_eq!(now["words"], words("Three"));

    let late = second.undone(&bench).await.expect("a version");
    assert_eq!(late.0, StatusCode::CONFLICT, "somebody saved since");
}

#[tokio::test]
async fn a_question_that_is_taken_back_asks_nobody_any_more() {
    let bench = Bench::new().await;
    let [acme, _] = two_workspaces();
    let open = || {
        let rows = bench.turns.rows(acme.id);
        rows.iter().filter(|row| row.closed.is_none()).count()
    };
    let template = bench.template("Spring").await;
    let german = format!("/{}/texts/de", id_of(&template));
    bench
        .done(Method::PUT, &german, save(1, &words("Hello")))
        .await;
    let call = json!({ "templateId": template["id"] });
    let asked = Done::new(&bench, "save_template_version", call.clone()).await;
    let version = asked.answer["versions"][0]["id"].clone();
    assert_eq!(asked.answer["asked"], json!([version]));
    assert_eq!(open(), 1);
    let twice = Done::new(&bench, "save_template_version", call.clone()).await;
    assert_eq!(twice.answer["asked"], json!([]), "it waited already");
    assert_eq!(twice.undone(&bench).await, None);

    let (status, answer) = asked.undone(&bench).await.expect("a version");
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["versions"][0]["id"], version);
    assert_eq!(answer["versions"][0]["state"], "not-approved");
    assert_eq!(open(), 0);
    let closed = bench.turns.rows(acme.id)[0].closed.clone();
    assert_eq!(closed.map(|closed| closed.how), Some(HowClosed::Gone));
    assert_eq!(read(&bench, &template).await["versions"], json!([]));
    assert_eq!(saved_versions(&bench, &template).await.len(), 1);
    let (status, refused) = asked.undone(&bench).await.expect("a version");
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], "not_waiting");
    let sentence = "None of these versions waits for approval any more.";
    assert_eq!(refused["message"], sentence);

    let again = Done::new(&bench, "save_template_version", call).await;
    assert_eq!(again.answer["asked"], json!([version]), "the same version");
    assert_eq!(open(), 1);
}
