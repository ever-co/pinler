// SPDX-License-Identifier: Apache-2.0
//! A project keeps its questions where no other module helps. What research knows and nobody could read is never shown as
//! nothing.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::principal::Principal;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_research_api::Research;
use ever_pinler_research_api::testing::FakeResearch;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::{Alone, a_project, alone, project_id, send};

const TWO: [&str; 2] = ["Which salon app is best?", "How do I cut no-shows?"];
const NOT_NOW: &str = "A part of Pinler this needs is not available now.";
const ROUTES_UNREAD: &str = "Research is not available in this workspace, so the answer routes that ask these questions could not be read.";

/// The first project of a workspace and somebody of it.
async fn a_server() -> (Alone, Principal) {
    let server = alone().await;
    let [acme, _] = two_workspaces();
    server.projects.add(a_project(&acme, 1));
    (server, operator_of(&acme))
}

async fn ask(
    host: &TestHost,
    caller: &Principal,
    method: Method,
    rest: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let path = format!("/v1/projects/{}/{rest}", project_id(1).uuid());
    send(host, caller, method, &path, body).await
}

fn list(revision: i32, questions: &[&str], competitors: &[&str]) -> Value {
    json!({ "revision": revision, "questions": questions, "competitors": competitors })
}

fn switched_off(host: TestHost) -> TestHost {
    host.switched_off::<dyn Research>()
        .switched_off::<dyn ResearchData>()
}

#[tokio::test]
async fn questions_are_kept_and_suggested_without_research_or_a_profile() {
    let (server, caller) = a_server().await;
    let ask = async |method, rest: &str, body| ask(&server.host, &caller, method, rest, body).await;
    let rival = ["rival.example"];
    let (status, empty) = ask(Method::GET, "buyer-questions", None).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert_eq!(
        empty.get("routesProblem"),
        None,
        "there is no question to look for"
    );
    let (status, saved) = ask(Method::PUT, "buyer-questions", Some(list(0, &TWO, &rival))).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["questions"][1]["routes"], json!([]));
    assert_eq!(saved["routesProblem"], ROUTES_UNREAD);
    let (status, saved) = ask(
        Method::PUT,
        "buyer-questions",
        Some(list(1, &TWO[..1], &rival)),
    )
    .await;
    assert_eq!((status, &saved["paused"]), (StatusCode::OK, &json!(0)));
    assert_eq!(saved["revision"], 2);
    let (_, read) = ask(Method::GET, "buyer-questions", None).await;
    assert_eq!(read["routesProblem"], ROUTES_UNREAD);

    let suggestions = "buyer-questions/suggestions";
    let (status, answer) = ask(Method::POST, suggestions, Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let question = &answer["suggestions"][0]["question"];
    assert_eq!(question, "What are the best alternatives to rival.example?");
    let sources = json!({
        "keywordRuns": 0, "categories": 0, "competitors": 1,
        "keywordsProblem":
            "Research is not available in this workspace, so its keyword research could not be read.",
    });
    assert_eq!(answer["sources"], sources);

    let route = json!({ "providerId": "made-up-answers", "intervalMinutes": 1440 });
    let (status, refused) = ask(Method::POST, "buyer-questions/track", Some(route)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
}

#[tokio::test]
async fn what_answers_cited_is_refused_when_it_cannot_be_read() {
    let (server, caller) = a_server().await;
    let off = switched_off(server.again());
    let check = format!("cited-pages/{}/check", "a1".repeat(32));
    let asked = [
        (Method::GET, "cited-pages?days=30&limit=5", None),
        (Method::POST, check.as_str(), None),
        // Whether the project ran keyword research is not known, so nobody is told to run some.
        (Method::POST, "buyer-questions/suggestions", Some(json!({}))),
        (Method::POST, "prospects/refresh", None),
    ];
    for host in [&server.host, &off] {
        for (method, rest, body) in &asked {
            let (status, refused) = ask(host, &caller, method.clone(), rest, body.clone()).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{rest}: {refused}");
            assert_eq!(refused["message"], NOT_NOW, "{rest}");
        }
        let lines = json!({ "addresses": ["lists.example.net"] });
        let (status, imported) =
            ask(host, &caller, Method::POST, "prospects/import", Some(lines)).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "a pasted page needs no research: {imported}"
        );
    }
}

#[tokio::test]
async fn no_question_is_removed_while_its_schedules_cannot_be_paused() {
    let (server, caller) = a_server().await;
    let off = switched_off(server.again());
    let ask = async |method, body| ask(&off, &caller, method, "buyer-questions", body).await;
    let (status, saved) = ask(Method::PUT, Some(list(0, &TWO, &[]))).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, refused) = ask(Method::PUT, Some(list(1, &TWO[..1], &[]))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(
        refused["message"],
        "Research is switched off here, so the schedules of the questions you removed cannot be paused. An owner can switch it on in Settings, then save again."
    );
    let (_, kept) = ask(Method::GET, None).await;
    assert_eq!(kept["revision"], 1, "nothing was saved");
    assert_eq!(kept["questions"][1]["question"], TWO[1]);
    let three = [TWO[0], TWO[1], "Which app sends reminders?"];
    let (status, saved) = ask(Method::PUT, Some(list(1, &three, &["rival.example"]))).await;
    assert_eq!(status, StatusCode::OK, "adding asks for no pause: {saved}");
}

#[tokio::test]
async fn a_list_whose_answer_cannot_be_read_is_not_saved() {
    let (server, caller) = a_server().await;
    // Its research knows no project, so it refuses every question about one.
    let nobody = json!({
        "now": "2026-01-05T09:00:00Z", "projects": [], "operations": [], "runs": [], "watches": [],
        "schedules": [], "actions": [], "briefs": [], "figures": {}, "estimates": {},
    });
    let research = FakeResearch::from_file(&nobody.to_string()).expect("the research");
    let host = server.again().offer::<dyn Research>(Arc::new(research));
    let (status, refused) = ask(
        &host,
        &caller,
        Method::PUT,
        "buyer-questions",
        Some(list(0, &TWO, &[])),
    )
    .await;
    assert!(!status.is_success(), "{refused}");
    let (status, saved) = ask(
        &server.host,
        &caller,
        Method::PUT,
        "buyer-questions",
        Some(list(0, &TWO, &[])),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the first save is still open: {saved}"
    );
}
