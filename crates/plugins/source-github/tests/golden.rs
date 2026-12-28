// SPDX-License-Identifier: Apache-2.0
//! Every call of the old GitHub clients, replayed from their recordings: the same requests in the same order, with
//! the same headers and bodies, and the same answer or the same sentence with the same retry flag.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at a recording it cannot replay"
)]

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, Call, Failure, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_source_github::{API_URL, GitHub};
use ever_pinler_source_control_api::{
    BranchIn, DeleteFile, EnsureBranch, FileAt, FindIssue, FindPull, MentionsOf, OpenIssue,
    OpenPull, PathIn, PullIn, RenamePull, Repository, SourceControl, ThreadIn, ThreadKind,
    WriteFile,
};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Map, Value, json};

/// The recording of the old reader's tests.
const READER: &str = include_str!("../../../../tests/golden/extensions/old-github-reader.json");
/// The recording of both clients under every refusal GitHub gives.
const REFUSALS: &str =
    include_str!("../../../../tests/golden/extensions/missing-source-control.json");
/// The made-up address the recorded origins become.
const ORIGIN: &str = "https://code.example.test";

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// The calls of a recording, with the name of their test.
fn calls(recording: &str) -> Vec<(String, Value)> {
    let file: Value = serde_json::from_str(recording).expect("a recording");
    let tests = file["tests"].as_array().cloned().unwrap_or_default();
    let mut calls = Vec::new();
    for test in tests {
        let name = test["name"]
            .as_array()
            .and_then(|names| names.last())
            .cloned();
        let name = name
            .and_then(|name| name.as_str().map(str::to_owned))
            .unwrap_or_default();
        for call in test["calls"].as_array().cloned().unwrap_or_default() {
            calls.push((name.clone(), call));
        }
    }
    calls
}

/// The route of a recorded address, without the origin the recording used, and its query.
fn route(call: &Value, url: &str) -> (String, Map<String, Value>) {
    let origin = call["settings"][API_URL]
        .as_str()
        .expect("the recorded origin");
    let rest = url
        .strip_prefix(origin)
        .expect("an address at the recorded origin");
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let pairs = url::form_urlencoded::parse(query.as_bytes());
    let query = pairs.map(|(key, value)| (key.into_owned(), Value::from(value.into_owned())));
    (path.to_owned(), query.collect())
}

/// A body the recording wrote as `{ "$repeat": text, "count": n }` comes back whole.
fn expanded(value: &Value) -> Value {
    match value {
        Value::Object(members) => {
            if let (Some(text), Some(count)) = (members.get("$repeat"), members.get("count")) {
                let text = text.as_str().expect("a repeated text");
                let count = usize::try_from(count.as_u64().expect("a count")).expect("a count");
                return Value::String(text.repeat(count));
            }
            let members = members
                .iter()
                .map(|(name, value)| (name.clone(), expanded(value)));
            Value::Object(members.collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(expanded).collect()),
        other => other.clone(),
    }
}

/// The exchanges of one call, as a file of the stand-in. Each answers once, in its turn.
fn stand_in(call: &Value) -> String {
    let exchanges = call["exchanges"].as_array().cloned().unwrap_or_default();
    let written: Vec<Value> = exchanges
        .iter()
        .enumerate()
        .map(|(at, exchange)| {
            let recorded = &exchange["request"];
            let (path, query) = route(call, recorded["url"].as_str().expect("an address"));
            let mut request = json!({
                "method": recorded["method"],
                "url": path,
                "query": query,
                "headers": recorded["headers"],
            });
            if let Some(body) = recorded["body"].get("json") {
                request["body"] = body.clone();
            }
            json!({
                "name": format!("call {at}"),
                "request": request,
                "answer": answer(call, exchange),
                "times": 1,
            })
        })
        .collect();
    json!({ "exchanges": written }).to_string()
}

/// The recorded answer, its links at the made-up origin. A call that failed is a refused connection; one cut short
/// after its headers has no body.
fn answer(call: &Value, exchange: &Value) -> Value {
    if exchange.get("failure").is_some() {
        return json!({ "reason": "connection_refused" });
    }
    let recorded = &exchange["answer"];
    let origin = call["settings"][API_URL]
        .as_str()
        .expect("the recorded origin");
    let headers = recorded["headers"].as_object().cloned().unwrap_or_default();
    let headers: Map<String, Value> = headers
        .into_iter()
        .map(|(name, value)| (name, Value::from(text(&value).replace(origin, ORIGIN))))
        .collect();
    let mut answer = json!({ "status": recorded["status"], "headers": headers });
    if let Some(body) = recorded.get("json") {
        answer["json"] = expanded(body);
    }
    if let Some(text) = recorded.get("text") {
        answer["text"] = text.clone();
    }
    answer
}

/// The plugin with the token a call of the account was given, at the made-up origin.
fn github(token: Option<&str>, outbound: Arc<Recorded>) -> Arc<dyn SourceControl> {
    let account: BTreeMap<String, Secret> = token
        .map(|token| ("token".to_owned(), Secret::new(token)))
        .into_iter()
        .collect();
    let settings: HashMap<String, String> =
        HashMap::from([(API_URL.to_owned(), ORIGIN.to_owned())]);
    let env = Env::from_source(settings).declared(&GitHub.manifest().env);
    let host = HostHandle::builder(GitHub.manifest().id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(env.expect("the declared settings"))
        .credentials(Credentials::new(account))
        .outbound(outbound)
        .build();
    let mut registrar = Registrar::default();
    GitHub.register(&mut registrar);
    let registrations = registrar.into_registrations();
    let built = (registrations[0].factory)(host).expect("the source is built");
    built
        .get::<dyn SourceControl>()
        .expect("a source-control host")
}

fn text(value: &Value) -> String {
    value.as_str().expect("a text").to_owned()
}

fn number(value: &Value) -> u64 {
    value.as_u64().expect("a number")
}

fn out<T: serde::Serialize>(answer: Answer<T>) -> Answer<Value> {
    answer.map(|value| serde_json::to_value(value).expect("JSON"))
}

/// The call of the old reader, made on the plugin. `repository` is read through `facts`, which reads it first.
async fn read(source: &dyn SourceControl, name: &str, input: &[Value]) -> Answer<Value> {
    let repository = Repository {
        repository: text(&input[0]),
    };
    let path_in = || PathIn {
        repository: text(&input[0]),
        path: text(&input[1]),
    };
    match name {
        "facts" | "repository" => out(source.facts(&call(), repository).await),
        "file" => out(source.file(&call(), path_in()).await),
        "head" => {
            let head = source.head(&call(), repository).await?;
            let old =
                head.map(|head| json!({ "branch": head.branch, "sha": head.sha, "content": "" }));
            Ok(old.unwrap_or(Value::Null))
        }
        "exists" => out(source.exists(&call(), path_in()).await),
        "thread" => {
            let kind = if input[1] == "pull-request" {
                ThreadKind::PullRequest
            } else {
                ThreadKind::Issue
            };
            let thread = ThreadIn {
                repository: text(&input[0]),
                kind,
                number: number(&input[2]),
            };
            out(source.thread(&call(), thread).await)
        }
        "mentions" => {
            let term = MentionsOf {
                repository: text(&input[0]),
                term: text(&input[1]),
            };
            out(source.mentions(&call(), term).await)
        }
        _ => panic!("the reader had no function {name}"),
    }
}

/// The call of the old account client, made on the plugin connected with the token it was given.
async fn step(source: &dyn SourceControl, name: &str, input: &[Value]) -> Answer<Value> {
    let repository = || text(&input[1]);
    let given = |at: usize, member: &str| text(&input[at][member]);
    match name {
        "identify" => out(source.identify(&call(), Nothing {}).await),
        "repository" => {
            let asked = Repository {
                repository: repository(),
            };
            out(source.repository(&call(), asked).await)
        }
        "fork" => {
            let asked = Repository {
                repository: repository(),
            };
            Ok(json!(source.fork(&call(), asked).await?.repository))
        }
        "branchHead" => {
            let branch = BranchIn {
                repository: repository(),
                branch: text(&input[2]),
            };
            Ok(json!(source.branch_head(&call(), branch).await?.sha))
        }
        "ensureBranch" => {
            let ensure = EnsureBranch {
                repository: repository(),
                branch: text(&input[2]),
                sha: text(&input[3]),
                default_branch: text(&input[4]),
            };
            source
                .ensure_branch(&call(), ensure)
                .await
                .map(|_| Value::Null)
        }
        "readFile" => {
            let at = FileAt {
                repository: repository(),
                path: text(&input[2]),
                reference: text(&input[3]),
            };
            out(source.read_file(&call(), at).await)
        }
        "writeFile" => {
            let write = WriteFile {
                repository: repository(),
                path: text(&input[2]),
                branch: given(3, "branch"),
                content: given(3, "content"),
                message: given(3, "message"),
                sha: input[3]["sha"].as_str().map(str::to_owned),
            };
            source.write_file(&call(), write).await.map(|_| Value::Null)
        }
        "deleteFile" => {
            let delete = DeleteFile {
                repository: repository(),
                path: text(&input[2]),
                branch: given(3, "branch"),
                message: given(3, "message"),
                sha: given(3, "sha"),
            };
            source
                .delete_file(&call(), delete)
                .await
                .map(|_| Value::Null)
        }
        _ => threads(source, name, input).await,
    }
}

/// The calls of the account client about pull requests and issues.
async fn threads(source: &dyn SourceControl, name: &str, input: &[Value]) -> Answer<Value> {
    let repository = || text(&input[1]);
    let given = |at: usize, member: &str| text(&input[at][member]);
    match name {
        "pullState" => {
            let pull = PullIn {
                repository: repository(),
                number: number(&input[2]),
            };
            out(source.pull_state(&call(), pull).await)
        }
        "findPull" => {
            let find = FindPull {
                repository: repository(),
                head: text(&input[2]),
            };
            out(source.find_pull(&call(), find).await)
        }
        "openPull" => {
            let open = OpenPull {
                repository: repository(),
                title: given(2, "title"),
                body: given(2, "body"),
                head: given(2, "head"),
                base: given(2, "base"),
                from_fork: input.get(3).and_then(Value::as_bool).unwrap_or(true),
            };
            out(source.open_pull(&call(), open).await)
        }
        "retitlePull" => {
            let rename = RenamePull {
                repository: repository(),
                number: number(&input[2]),
                title: text(&input[3]),
            };
            source
                .rename_pull(&call(), rename)
                .await
                .map(|_| Value::Null)
        }
        "findIssue" => {
            let since = input[2]["since"].as_str().unwrap_or("1970-01-01T00:00:00Z");
            let find = FindIssue {
                repository: repository(),
                login: given(2, "login"),
                title: given(2, "title"),
                since: since.to_owned(),
            };
            out(source.find_issue(&call(), find).await)
        }
        "openIssue" => {
            let open = OpenIssue {
                repository: repository(),
                title: given(2, "title"),
                body: given(2, "body"),
            };
            out(source.open_issue(&call(), open).await)
        }
        _ => panic!("the account client had no function {name}"),
    }
}

/// Replays one recorded call and compares what it asked and what it gave. A repository the old reader gave as GitHub
/// sent it is no answer of the contract, so only its refusals are replayed.
async fn replay(test: &str, call: &Value) {
    let function = call["fn"].as_str().expect("a function");
    let is_raw_row = function == "GitHubReader.prototype.repository" && !call["output"].is_null();
    if is_raw_row {
        return;
    }
    let input = call["input"].as_array().cloned().unwrap_or_default();
    let case = format!("{test}: {function} {input:?}");
    let outbound = Arc::new(Recorded::from_files(&[&stand_in(call)]));
    let (client, name) = function.split_once(".prototype.").expect("a method");
    let answer = if client == "GitHubAccount" {
        let token = input[0].as_str();
        step(&*github(token, Arc::clone(&outbound)), name, &input).await
    } else {
        read(&*github(None, Arc::clone(&outbound)), name, &input).await
    };
    compare_asked(&case, call, &outbound);
    if let Some(sentence) = call.get("error") {
        let error = answer.expect_err(&case);
        assert_eq!(error.person.as_deref(), sentence.as_str(), "{case}");
        let retried = call.get("retry").and_then(Value::as_bool);
        let retried = retried.unwrap_or_else(|| call["status"] == 502);
        assert_eq!(error.kind == Failure::Retry, retried, "{case}: {error:?}");
        return;
    }
    let expected = call.get("output").cloned().unwrap_or(Value::Null);
    assert_eq!(answer.expect(&case), expected, "{case}");
}

/// Each recorded request went out once, in its order, with the same body.
fn compare_asked(case: &str, call: &Value, outbound: &Recorded) {
    let exchanges = call["exchanges"].as_array().cloned().unwrap_or_default();
    let asked = outbound.asked();
    assert_eq!(asked.len(), exchanges.len(), "{case}: {asked:?}");
    for (at, (request, exchange)) in asked.iter().zip(&exchanges).enumerate() {
        let recorded = &exchange["request"];
        let (path, _) = route(call, recorded["url"].as_str().expect("an address"));
        assert_eq!(request.url.path(), path, "{case}: request {at}");
        let body: Value = serde_json::from_slice(&request.body.0).unwrap_or(Value::Null);
        let wanted = recorded["body"].get("json").cloned().unwrap_or(Value::Null);
        assert_eq!(body, wanted, "{case}: the body of request {at}");
    }
}

#[tokio::test]
async fn the_reads_ask_and_answer_as_the_old_reader_did() {
    let recorded = calls(READER);
    assert_eq!(recorded.len(), 14, "the calls of the old reader's tests");
    for (test, call) in recorded {
        replay(&test, &call).await;
    }
}

#[tokio::test]
async fn every_refusal_of_github_gives_the_old_sentence_and_retry_flag() {
    let recorded = calls(REFUSALS);
    assert_eq!(recorded.len(), 212, "both clients under every refusal");
    for (test, call) in recorded {
        replay(&test, &call).await;
    }
}
