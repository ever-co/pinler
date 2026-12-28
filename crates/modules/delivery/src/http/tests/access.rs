// SPDX-License-Identifier: Apache-2.0
//! Who may do what.

use ever_pinler_core::id::AssistantRunId;
use ever_pinler_core::principal::WorksFor;
use ever_pinler_module_api::tools_of;

use super::*;

struct Everything {
    questions: Vec<(Method, String, Value)>,
    adding: (Method, String, Value),
    choosing: (Method, String, Value),
    separating: (Method, String, Value),
    lifting: (Method, String, Value),
}

impl Everything {
    async fn of(server: &Server) -> Self {
        server.put_on(server.boats, &["ines@example.com"]).await;
        let id = server.cause_of(server.boats, "ines@example.com").await;
        let at = |rest: &str| of(server.boats, rest);
        let settings = mail_of(server.boats, "/settings");
        let separate = mail_of(server.boats, "/separate-clients");
        Self {
            questions: vec![
                (Method::POST, at("/search"), json!({})),
                (
                    Method::POST,
                    at("/check"),
                    json!({ "addresses": ["ines@example.com"] }),
                ),
                (Method::GET, settings.clone(), Value::Null),
            ],
            adding: (
                Method::POST,
                at(""),
                json!({ "entries": ["ben@example.com"], "level": "project" }),
            ),
            choosing: (
                Method::PUT,
                settings,
                json!({ "leaveOutSharedAddresses": true }),
            ),
            separating: (Method::PUT, separate, json!({ "separateClients": true })),
            lifting: (
                Method::POST,
                at(&format!("/{id}/lift")),
                json!({ "why": "They asked for it on the phone." }),
            ),
        }
    }
}

/// What somebody gets for each kind of operation: the code of the refusal, or that it worked.
async fn gets(server: &Server, caller: &Principal, every: &Everything) -> [Vec<String>; 5] {
    let one = std::slice::from_ref;
    let kinds = [
        &every.questions,
        one(&every.adding),
        one(&every.choosing),
        one(&every.separating),
        one(&every.lifting),
    ];
    let mut found = kinds.map(|_| Vec::new());
    for (kind, found) in kinds.into_iter().zip(&mut found) {
        for (method, path, body) in kind {
            let (status, answer) = server.ask(caller, method.clone(), path, body.clone()).await;
            found.push(if status == StatusCode::OK {
                "yes".to_owned()
            } else {
                answer["code"].as_str().unwrap_or("no code").to_owned()
            });
        }
        found.dedup();
    }
    found
}

fn assistant_of(role: Role) -> Principal {
    let Caller::Account(person) = somebody(1, role).caller else {
        panic!("an account");
    };
    Principal {
        caller: Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(3)),
            works_for: WorksFor::Account(person),
        },
        ..owner()
    }
}

#[tokio::test]
async fn everybody_who_may_adds_and_only_an_owner_in_person_lifts() {
    let Caller::Account(person) = owner().caller else {
        panic!("an account");
    };
    let visitor = Principal {
        caller: Caller::Visitor {
            person,
            expires_at: None,
        },
        ..owner()
    };
    let table = [
        (
            "a viewer",
            somebody(3, Role::Viewer),
            [
                "yes",
                "viewer_read_only",
                "viewer_read_only",
                "viewer_read_only",
                "viewer_read_only",
            ],
        ),
        (
            "an editor",
            editor(),
            [
                "yes",
                "yes",
                "owner_required",
                "owner_required",
                "forbidden",
            ],
        ),
        (
            "a visitor",
            visitor,
            [
                "yes",
                "ACCOUNT_REQUIRED",
                "ACCOUNT_REQUIRED",
                "ACCOUNT_REQUIRED",
                "ACCOUNT_REQUIRED",
            ],
        ),
        (
            "a key of today",
            key_with(&["read", "research"]),
            ["key_not_allowed"; 5],
        ),
        (
            "a key that reads",
            key_with(&["delivery.read"]),
            [
                "yes",
                "key_not_allowed",
                "key_not_allowed",
                "key_not_allowed",
                "key_not_allowed",
            ],
        ),
        (
            "a key that writes",
            key_with(&["delivery.write"]),
            [
                "yes",
                "yes",
                "key_not_allowed",
                "needs_person",
                "needs_person",
            ],
        ),
        (
            "the assistant of an owner",
            assistant_of(Role::Owner),
            ["yes", "yes", "needs_person", "needs_person", "needs_person"],
        ),
        ("an owner", owner(), ["yes"; 5]),
    ];
    for separate in [false, true] {
        let server = Server::new().await;
        let bench = &server.desk.bench;
        bench.separate_clients(&workspace(), separate).await;
        let every = Everything::of(&server).await;
        for (name, caller, expected) in &table {
            let found = gets(&server, caller, &every).await;
            let expected = expected.map(|code| vec![code.to_owned()]);
            assert_eq!(found, expected, "{name}, separate clients {separate}");
        }
    }
}

/// An assistant that works for an owner brings the owner with it, so what it must not change has no tool at all.
#[test]
fn no_tool_lifts_an_entry_or_changes_who_gets_mail() {
    let (tools, problems) = tools_of(&DeliveryModule);
    assert_eq!(problems, Vec::<String>::new());
    let mut names: Vec<String> = tools
        .iter()
        .map(|tool| tool.note.name.to_string())
        .collect();
    names.sort();
    let expected = [
        "add_do_not_write",
        "check_do_not_write",
        "get_delivery_settings",
        "list_do_not_write",
    ];
    assert_eq!(names, expected);
}

#[tokio::test]
async fn the_sentence_for_an_editor_names_who_lifts() {
    let server = Server::new().await;
    let every = Everything::of(&server).await;
    let (method, path, body) = every.lifting;
    let (_, refused) = server
        .ask(&editor(), method.clone(), &path, body.clone())
        .await;
    assert_eq!(refused["message"], "Only an owner lifts this, in person.");
    let writes = key_with(&["delivery.write"]);
    let (_, refused) = server.ask(&writes, method, &path, body).await;
    let page = format!("/projects/{}/delivery/blocked", server.boats.uuid());
    assert!(refused.to_string().contains(&page), "{refused}");
}

/// The public demo is a flag of the installation, which the guard of the test host does not raise.
#[test]
fn the_demo_keeps_no_list_and_every_page_may_ask() {
    let (_, document, _) = DeliveryModule.router().into_parts();
    let document = serde_json::to_value(&document).expect("a document");
    let paths = document["paths"].as_object().expect("paths");
    let operations = paths.values().filter_map(Value::as_object).flatten();
    let sentence = "The demo writes to nobody. Open your own workspace to keep this list.";
    let mut count = 0;
    for (_, operation) in operations {
        let access = &operation[ever_pinler_http::POLICY_EXTENSION]["access"];
        assert_eq!(access["demo_unavailable"], sentence, "{operation}");
        assert_eq!(access["browser"], true, "{operation}");
        count += 1;
    }
    assert_eq!(count, 7);
}

#[tokio::test]
async fn the_project_of_another_workspace_is_not_there() {
    let server = Server::new().await;
    let [_, birch] = two_workspaces();
    let theirs = server.desk.bench.site(&birch, "birch.test");
    let path = of(theirs, "/search");
    let (status, _) = server.ask(&owner(), Method::POST, &path, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let body = json!({ "entries": ["ines@example.com"], "level": "project" });
    let (status, _) = server
        .ask(&owner(), Method::POST, &of(theirs, ""), body)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
