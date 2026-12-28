// SPDX-License-Identifier: Apache-2.0
//! Only a person approves what goes out in the name of a product: a destination, an entry, a press release, the public
//! report and the public badge.

use std::collections::BTreeSet;

use ever_pinler_core::access::APPROVE;
use ever_pinler_core::id::{AssistantRunId, KeyId, PersonId};
use ever_pinler_core::principal::{Caller, Person, Role, WorksFor};
use ever_pinler_http::ThroughTool;
use ever_pinler_module_api::tools_of;

use super::*;

/// How a request arrives.
#[derive(Debug, Clone, Copy)]
enum Way {
    /// From a program.
    Plain,
    /// From a page of the app.
    Page,
    /// From a tool, as the chat of the app calls one.
    Tool,
}

/// An operation that stands for the word of a person.
struct Asked {
    tool: &'static str,
    path: String,
    /// The page where a person gives their word.
    page: String,
}

/// Every one of them, about records nobody has.
fn of_a_person(project: ProjectId) -> [Asked; 7] {
    let one = CountedIds::nth(0x51);
    let project = format!("/projects/{}", project.uuid());
    let asked = |tool, path: &str, page: &str| Asked {
        tool,
        path: format!("/v1{project}/{path}"),
        page: format!("{project}/{page}"),
    };
    let entry = format!("submissions/entries/{one}");
    [
        asked(
            "approve_campaign_targets",
            "submission-campaign/approve-all",
            "submissions",
        ),
        asked(
            "approve_press_release",
            &format!("press-releases/{one}/approve"),
            "press",
        ),
        asked(
            "approve_submission",
            &format!("submissions/{one}/approve"),
            &entry,
        ),
        asked(
            "decide_campaign_target",
            "submission-campaign/targets",
            "submissions",
        ),
        asked("enable_listing_badge", "submissions/badge", "submissions"),
        asked(
            "record_submission_result",
            &format!("submissions/{one}/result"),
            &entry,
        ),
        asked(
            "share_submission_report",
            "submissions/report/share",
            "submissions",
        ),
    ]
}

/// A key with every scope this could need.
fn key() -> Caller {
    Caller::IntegrationKey {
        id: KeyId(CountedIds::nth(0x4E)),
        scopes: BTreeSet::from([APPROVE]),
    }
}

impl Server {
    async fn arrives(&self, caller: &Caller, way: Way, asked: &Asked) -> (StatusCode, Value) {
        let request = Request::builder().method(Method::POST).uri(&asked.path);
        let request = request.header(header::CONTENT_TYPE, "application/json");
        let mut request = request.body(Body::from("{}")).expect("a request");
        if matches!(way, Way::Tool) {
            request.extensions_mut().insert(ThroughTool);
        }
        let caller = Principal {
            workspace: two_workspaces()[0].clone(),
            caller: caller.clone(),
        };
        let (host, grants) = (&self.host, Grants::default());
        let answer = if matches!(way, Way::Page) {
            let sent = host.send_from_page(&SubmissionsModule, grants, Some(&caller), request);
            sent.await
        } else {
            let sent = host.send_guarded(&SubmissionsModule, grants, Some(&caller), request);
            sent.await
        };
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 1_000_000).await;
        let body = serde_json::from_slice(&body.expect("a body"));
        (status, body.expect("json"))
    }
}

/// The table of these tests names every tool that waits for the yes of a person.
#[test]
fn the_seven_are_the_tools_a_person_decides() {
    let (tools, _) = tools_of(&SubmissionsModule);
    let tools = tools.iter().filter(|tool| tool.note.decision.is_some());
    let mut tools: Vec<&str> = tools.map(|tool| tool.note.name.as_str()).collect();
    tools.sort_unstable();
    let project = ProjectId::from(CountedIds::nth(1));
    assert_eq!(tools, of_a_person(project).map(|asked| asked.tool));
}

/// A program reads where a person does it, and nothing of its request reaches the module.
#[tokio::test]
async fn a_program_is_refused_with_the_page_where_a_person_decides() {
    let server = server().await;
    let project = server.project(&two_workspaces()[0]);
    let assistant = Caller::Assistant {
        assistant: None,
        run: AssistantRunId(CountedIds::nth(0x6E)),
        works_for: WorksFor::LocalOwner,
    };
    let programs = [
        (Caller::OperatorKey, Way::Plain),
        (Caller::OperatorKey, Way::Tool),
        (assistant, Way::Plain),
    ];
    for asked in of_a_person(project) {
        for (caller, way) in &programs {
            let (status, refused) = server.arrives(caller, *way, &asked).await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{}, {way:?}: {refused}",
                asked.tool
            );
            assert_eq!(
                (&refused["code"], &refused["message"], &refused["approveAt"]),
                (
                    &json!("needs_person"),
                    &json!("A person approves this."),
                    &json!(asked.page)
                )
            );
        }
        let (status, refused) = server.arrives(&key(), Way::Plain, &asked).await;
        assert_eq!(
            (status, &refused["code"]),
            (StatusCode::FORBIDDEN, &json!("key_not_allowed")),
            "{}",
            asked.tool
        );
    }
    assert_eq!(server.host.reached(), None);
}

/// Their own session is theirs also where the chat calls the tool after their yes. Whoever opened a page of the app with
/// the key of the operator is a person too.
#[tokio::test]
async fn a_person_reaches_every_one_of_them() {
    let server = server().await;
    let project = server.project(&two_workspaces()[0]);
    let mira = Caller::Account(Person {
        id: PersonId(CountedIds::nth(0x7E)),
        own_workspace: two_workspaces()[0].id,
        role: Role::Editor,
    });
    let persons = [
        (Caller::LocalOwner, Way::Plain),
        (Caller::LocalOwner, Way::Tool),
        (mira.clone(), Way::Page),
        (mira, Way::Tool),
        (Caller::OperatorKey, Way::Page),
    ];
    for asked in of_a_person(project) {
        for (caller, way) in &persons {
            let (status, answer) = server.arrives(caller, *way, &asked).await;
            let is_refused = matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN);
            assert!(!is_refused, "{}, {way:?}: {answer}", asked.tool);
            let reached = server.host.reached().expect("a request");
            assert_eq!(reached.path(), asked.path, "{way:?}");
        }
    }
}
