// SPDX-License-Identifier: Apache-2.0
//! What a member of a workspace gets from the seven operations, against the tables, a project service without a
//! database and the kinds of a made-up build. Each test names the old check it keeps.

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{AlertKinds, DeclaredKind, Module as _};
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};

use crate::AlertsModule;
use crate::raise::tests::kinds_of_the_build;
use crate::tables::tests::{an_alert, database};
use crate::tables::{Delivery, entry, rule};

const PROJECT: Uuid = Uuid::from_u128(0xA1E7);
const SECOND: Uuid = Uuid::from_u128(0xA1E8);
const ELSEWHERE: Uuid = Uuid::from_u128(0xB1E7);
/// The first project of the fixture of research.
const RESEARCHED: Uuid = Uuid::from_u128(0x0195_5000_0000_7000_8000_0000_0000_d001);

pub(crate) struct Server {
    pub(crate) database: TestDatabase,
    /// Fails the test when a statement of the module names no workspace.
    _statements: NamedWorkspaces,
    pub(crate) host: TestHost,
    pub(crate) module: AlertsModule,
    owner: Principal,
}

fn project(id: Uuid, workspace: usize) -> Project {
    Project {
        id: ProjectId::from(id),
        workspace_id: two_workspaces()[workspace].id,
        name: "Example".to_owned(),
        domain: "example.com".to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    }
}

/// Two projects of the first workspace and one of the second, and the kinds of a made-up build.
pub(crate) async fn server_with(more: impl FnOnce(TestHost) -> TestHost) -> Server {
    let database = database().await;
    let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
    projects.add(project(PROJECT, 0));
    projects.add(project(SECOND, 0));
    projects.add(project(ELSEWHERE, 1));
    projects.add(project(RESEARCHED, 0));
    let (app, statements) = database.app_naming_workspaces().await;
    let host = TestHost::new(app).offer::<dyn Projects>(Arc::new(projects));
    Server {
        database,
        _statements: statements,
        host: more(host),
        module: AlertsModule::new(kinds_of_the_build()),
        owner: operator_of(&two_workspaces()[0]),
    }
}

async fn server() -> Server {
    server_with(|host| host).await
}

impl Server {
    pub(crate) async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send_as(&self.owner, method, path, body).await
    }

    pub(crate) async fn send_as(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = Request::builder().method(method).uri(path);
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        };
        let request = request.expect("a request");
        let answer = self.host.send(&self.module, Some(caller), request).await;
        let status = answer.status();
        let bytes = to_bytes(answer.into_body(), 1_000_000)
            .await
            .expect("a body");
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).expect("json")
        };
        (status, value)
    }

    async fn create(&self, project: Uuid, kind: &str) -> Value {
        let body = json!({ "trigger": kind, "sinkId": "inbox" });
        let (status, made) = self
            .send(Method::POST, &rules_of(project), Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "{made}");
        made
    }

    /// Puts an alert of a rule straight into the table, with a change.
    pub(crate) async fn add_alert(
        &self,
        rule: Uuid,
        change: impl FnOnce(&mut entry::ActiveModel),
    ) -> Uuid {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let txn = self
            .database
            .app()
            .await
            .tenant_txn(&scope)
            .await
            .expect("a transaction");
        let found = rule::Entity::find_by_id(rule)
            .one(txn.conn())
            .await
            .expect("read");
        let mut row = an_alert(&found.expect("the rule"));
        change(&mut row);
        let id = row.id.clone().unwrap();
        entry::Entity::insert(row)
            .exec_without_returning(txn.conn())
            .await
            .expect("kept");
        txn.commit().await.expect("kept");
        id
    }
}

fn rules_of(project: Uuid) -> String {
    format!("/v1/projects/{project}/alert-rules")
}

fn alerts_of(project: Uuid) -> String {
    format!("/v1/projects/{project}/alerts")
}

fn message(answer: &Value) -> &str {
    answer["message"].as_str().unwrap_or_default()
}

fn id_of(value: &Value) -> Uuid {
    value["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .unwrap_or_default()
}

#[test]
fn the_document_lists_the_kinds_of_the_build_in_the_order_of_their_modules() {
    let (_, document, problems) = AlertsModule::new(kinds_of_the_build())
        .router()
        .into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let document = serde_json::to_value(document).expect("json");
    let listed = &document["components"]["schemas"]["AlertTrigger"]["enum"];
    assert_eq!(
        listed,
        &json!([
            "run-failed",
            "rank-changed",
            "listing-removed",
            "clicks-fell"
        ])
    );
    let names: Vec<_> = kinds_of_the_build()
        .all()
        .iter()
        .map(|one: &DeclaredKind| one.decl.kind.to_string())
        .collect();
    assert_eq!(listed, &json!(names));
}

#[tokio::test]
async fn the_channels_of_a_workspace_without_grants_are_its_inbox() {
    let server = server().await;
    let (status, listed) = server
        .send(
            Method::GET,
            &format!("/v1/projects/{PROJECT}/alert-sinks"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let inbox = json!([{
        "id": "inbox",
        "name": "Project inbox",
        "version": 1,
        "capability": "receive-research-alert",
        "external": false,
    }]);
    assert_eq!(listed, inbox);
    let (status, refused) = server
        .send(
            Method::GET,
            &format!("/v1/projects/{ELSEWHERE}/alert-sinks"),
            None,
        )
        .await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Project was not found.")
    );
}

#[tokio::test]
async fn a_new_project_has_no_rules_and_no_alerts() {
    let server = server().await;
    assert_eq!(
        server.send(Method::GET, &rules_of(PROJECT), None).await,
        (StatusCode::OK, json!([]))
    );
    assert_eq!(
        server.send(Method::GET, &alerts_of(PROJECT), None).await,
        (StatusCode::OK, json!([]))
    );
}

#[tokio::test]
async fn the_same_rule_again_gives_the_same_rule_paused_too() {
    let server = server().await;
    let made = server.create(PROJECT, "run-failed").await;
    let expected = json!({
        "id": made["id"],
        "projectId": PROJECT,
        "trigger": "run-failed",
        "sinkId": "inbox",
        "enabled": true,
        "createdAt": "2026-03-02T09:00:00.000Z",
    });
    assert_eq!(made, expected);
    assert_eq!(server.create(PROJECT, "run-failed").await, expected);
    let state = format!("{}/{}/state", rules_of(PROJECT), id_of(&made));
    let (status, paused) = server
        .send(Method::POST, &state, Some(json!({ "enabled": false })))
        .await;
    assert_eq!(
        (status, &paused["enabled"]),
        (StatusCode::OK, &json!(false))
    );
    let again = server.create(PROJECT, "run-failed").await;
    assert_eq!(again["enabled"], json!(false));
    assert_eq!(again["id"], made["id"]);
}

#[tokio::test]
async fn the_rules_of_a_project_come_newest_first() {
    let server = server().await;
    let first = server.create(PROJECT, "run-failed").await;
    server.host.clock().advance(time::Duration::seconds(1));
    let second = server.create(PROJECT, "listing-removed").await;
    let (status, listed) = server.send(Method::GET, &rules_of(PROJECT), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, json!([second, first]));
    assert_eq!(
        server.send(Method::GET, &rules_of(SECOND), None).await,
        (StatusCode::OK, json!([]))
    );
}

#[tokio::test]
async fn a_rule_is_refused_with_every_sentence_of_the_old_api() {
    let server = server().await;
    let kinds = "trigger must be one of the following values: run-failed, rank-changed, listing-removed, clicks-fell";
    let channel = "sinkId must match /^[a-z][a-z0-9-]{0,63}$/ regular expression";
    let both = format!("{kinds}, {channel}");
    let long = format!("a{}", "b".repeat(64));
    let cases = [
        (
            json!({ "trigger": "never", "sinkId": "inbox" }),
            kinds.to_owned(),
        ),
        (
            json!({ "trigger": "Run-failed", "sinkId": "inbox" }),
            kinds.to_owned(),
        ),
        (
            json!({ "trigger": " run-failed", "sinkId": "inbox" }),
            kinds.to_owned(),
        ),
        (json!({ "trigger": 1, "sinkId": "inbox" }), kinds.to_owned()),
        (json!({ "sinkId": "inbox" }), kinds.to_owned()),
        (json!({ "trigger": "run-failed" }), channel.to_owned()),
        (
            json!({ "trigger": "run-failed", "sinkId": "Inbox" }),
            channel.to_owned(),
        ),
        (
            json!({ "trigger": "run-failed", "sinkId": "" }),
            channel.to_owned(),
        ),
        (
            json!({ "trigger": "run-failed", "sinkId": long }),
            channel.to_owned(),
        ),
        (json!({}), both.clone()),
        (
            json!({ "trigger": "run-failed", "sinkId": "inbox", "extra": 1 }),
            "property extra should not exist".to_owned(),
        ),
    ];
    for (body, sentence) in cases {
        let shown = body.to_string();
        let (status, refused) = server
            .send(Method::POST, &rules_of(PROJECT), Some(body))
            .await;
        assert_eq!(
            (status, message(&refused)),
            (StatusCode::BAD_REQUEST, sentence.as_str()),
            "{shown}"
        );
    }
    let bad = json!({});
    let (status, refused) = server
        .send(Method::POST, &rules_of(ELSEWHERE), Some(bad))
        .await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::BAD_REQUEST, both.as_str()),
        "a bad body comes first"
    );
}

#[tokio::test]
async fn a_channel_the_workspace_may_not_use_is_unavailable() {
    let server = server().await;
    let sixty_four = format!("a{}", "b".repeat(63));
    for channel in ["local-file", "email", sixty_four.as_str()] {
        let body = json!({ "trigger": "run-failed", "sinkId": channel });
        let (status, refused) = server
            .send(Method::POST, &rules_of(PROJECT), Some(body))
            .await;
        assert_eq!(
            (status, message(&refused)),
            (StatusCode::BAD_REQUEST, "This alert sink is unavailable."),
            "{channel}"
        );
    }
    let body = json!({ "trigger": "run-failed", "sinkId": "local-file" });
    let (status, refused) = server
        .send(Method::POST, &rules_of(ELSEWHERE), Some(body))
        .await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Project was not found."),
        "the project comes first"
    );
}

#[tokio::test]
async fn a_rule_is_paused_and_resumed_only_through_its_project() {
    let server = server().await;
    let made = server.create(PROJECT, "run-failed").await;
    let state = |project: Uuid, rule: Uuid| format!("{}/{rule}/state", rules_of(project));
    let pause = Some(json!({ "enabled": false }));
    let (status, paused) = server
        .send(Method::POST, &state(PROJECT, id_of(&made)), pause.clone())
        .await;
    assert_eq!(
        (status, &paused["enabled"]),
        (StatusCode::OK, &json!(false))
    );
    let (status, again) = server
        .send(Method::POST, &state(PROJECT, id_of(&made)), pause.clone())
        .await;
    assert_eq!((status, again), (StatusCode::OK, paused));
    let resume = Some(json!({ "enabled": true }));
    let (status, resumed) = server
        .send(Method::POST, &state(PROJECT, id_of(&made)), resume)
        .await;
    assert_eq!(
        (status, &resumed["enabled"]),
        (StatusCode::OK, &json!(true))
    );
    let (status, refused) = server
        .send(Method::POST, &state(SECOND, id_of(&made)), pause.clone())
        .await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Alert rule was not found.")
    );
    let (status, refused) = server
        .send(
            Method::POST,
            &state(PROJECT, Uuid::from_u128(9)),
            pause.clone(),
        )
        .await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Alert rule was not found.")
    );
    let (status, refused) = server
        .send(Method::POST, &state(ELSEWHERE, id_of(&made)), pause)
        .await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Project was not found.")
    );
    for body in [
        json!({ "enabled": "true" }),
        json!({ "enabled": null }),
        json!({}),
    ] {
        let shown = body.to_string();
        let (status, refused) = server
            .send(
                Method::POST,
                &state(PROJECT, Uuid::from_u128(9)),
                Some(body),
            )
            .await;
        assert_eq!(
            (status, message(&refused)),
            (StatusCode::BAD_REQUEST, "enabled must be a boolean value"),
            "{shown}"
        );
    }
}

#[tokio::test]
async fn the_inbox_pages_by_25_and_the_project_comes_before_the_page() {
    let server = server().await;
    let made = server.create(PROJECT, "run-failed").await;
    let mut ids = Vec::new();
    for second in 0..27 {
        let at = TEST_NOW + time::Duration::seconds(second);
        ids.push(
            server
                .add_alert(id_of(&made), |row| row.created_at = Set(at))
                .await,
        );
    }
    ids.reverse();
    let page = |query: &str| format!("{}{query}", alerts_of(PROJECT));
    let shown = |answer: &Value| -> Vec<Uuid> {
        answer
            .as_array()
            .map_or_else(Vec::new, |all| all.iter().map(id_of).collect())
    };
    let (status, first) = server.send(Method::GET, &page(""), None).await;
    assert_eq!(
        (status, shown(&first)),
        (StatusCode::OK, ids[..25].to_vec())
    );
    let (_, last) = server
        .send(Method::GET, &page("?offset=26&limit=1"), None)
        .await;
    assert_eq!(shown(&last), ids[26..].to_vec());
    let (_, all) = server.send(Method::GET, &page("?limit=200"), None).await;
    assert_eq!(shown(&all).len(), 27);
    // One alert is found by its id, whatever page it is on.
    let behind = ids[26];
    let (_, one) = server
        .send(Method::GET, &page(&format!("?alertId={behind}")), None)
        .await;
    assert_eq!(shown(&one), [behind]);
    let (_, none) = server
        .send(Method::GET, &page(&format!("?alertId={ELSEWHERE}")), None)
        .await;
    assert_eq!(shown(&none), Vec::<Uuid>::new());
    let (status, _) = server
        .send(Method::GET, &page("?alertId=first"), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    for (query, sentence) in [
        ("?limit=201", "Page parameter outside supported range."),
        ("?limit=0", "Page parameter outside supported range."),
        ("?limit=1.5", "Invalid page parameter."),
        ("?offset=-1", "Invalid page parameter."),
    ] {
        let (status, refused) = server.send(Method::GET, &page(query), None).await;
        assert_eq!(
            (status, message(&refused)),
            (StatusCode::BAD_REQUEST, sentence),
            "{query}"
        );
    }
    let elsewhere = format!("{}?limit=0", alerts_of(ELSEWHERE));
    let (status, refused) = server.send(Method::GET, &elsewhere, None).await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Project was not found.")
    );
}

#[tokio::test]
async fn an_alert_shows_its_run_fields_empty_when_research_is_not_there() {
    let server = server().await;
    let made = server.create(PROJECT, "run-failed").await;
    let id = server.add_alert(id_of(&made), |_| {}).await;
    let (status, listed) = server.send(Method::GET, &alerts_of(PROJECT), None).await;
    assert_eq!(status, StatusCode::OK);
    let alert = &listed[0];
    assert_eq!(alert["id"], json!(id));
    assert_eq!(alert["providerId"], Value::Null);
    assert_eq!(alert["capability"], Value::Null);
    assert_eq!(alert["scheduleId"], Value::Null);
    assert_eq!(alert["delivery"], json!("delivered"));
    assert_eq!(alert["trigger"], json!("run-failed"));
    assert_eq!(alert["sinkId"], json!("inbox"));
    assert_eq!(alert["readAt"], Value::Null);
}

#[tokio::test]
async fn reading_an_alert_twice_keeps_the_first_time() {
    let server = server().await;
    let made = server.create(PROJECT, "run-failed").await;
    let id = server.add_alert(id_of(&made), |_| {}).await;
    let read = |project: Uuid, alert: Uuid| format!("{}/{alert}/read", alerts_of(project));
    let (status, first) = server
        .send(Method::POST, &read(PROJECT, id), Some(json!({})))
        .await;
    assert_eq!(
        (status, first.clone()),
        (
            StatusCode::OK,
            json!({ "id": id, "readAt": "2026-03-02T09:00:00.000Z" })
        )
    );
    server.host.clock().advance(time::Duration::seconds(5));
    assert_eq!(
        server.send(Method::POST, &read(PROJECT, id), None).await,
        (StatusCode::OK, first)
    );
    let (status, refused) = server.send(Method::POST, &read(SECOND, id), None).await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Alert was not found.")
    );
    let (status, refused) = server.send(Method::POST, &read(ELSEWHERE, id), None).await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Project was not found.")
    );
}

#[tokio::test]
async fn an_inbox_alert_is_never_sent_again() {
    let server = server().await;
    let made = server.create(PROJECT, "run-failed").await;
    let retry = |project: Uuid, alert: Uuid| format!("{}/{alert}/retry", alerts_of(project));
    let sentence = "Enable the rule and its granted external sink before retrying delivery.";
    for delivery in [Delivery::Delivered, Delivery::Failed, Delivery::Suppressed] {
        let id = server
            .add_alert(id_of(&made), |row| {
                row.delivery = Set(delivery);
                if delivery != Delivery::Delivered {
                    row.delivered_at = Set(None);
                }
            })
            .await;
        let (status, refused) = server.send(Method::POST, &retry(PROJECT, id), None).await;
        assert_eq!(
            (status, message(&refused)),
            (StatusCode::CONFLICT, sentence),
            "{delivery:?}"
        );
    }
    let (status, refused) = server
        .send(Method::POST, &retry(PROJECT, Uuid::from_u128(9)), None)
        .await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Alert was not found.")
    );
    let (status, refused) = server
        .send(Method::POST, &retry(ELSEWHERE, Uuid::from_u128(9)), None)
        .await;
    assert_eq!(
        (status, message(&refused)),
        (StatusCode::NOT_FOUND, "Project was not found.")
    );
}

#[test]
fn every_operation_has_its_tool_and_the_access_of_the_old_route() {
    let (_, document, problems) = AlertsModule::new(AlertKinds::default())
        .router()
        .into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let operations: Vec<_> = ever_pinler_http::each_operation(&document)
        .map(|(_, _, operation)| {
            let tool = operation
                .extensions
                .as_ref()
                .and_then(|all| all.get(ever_pinler_http::TOOL_EXTENSION))
                .and_then(|tool| tool["name"].as_str().map(str::to_owned));
            (
                operation.operation_id.clone().unwrap_or_default(),
                tool.unwrap_or_default(),
            )
        })
        .collect();
    let mut operations = operations;
    operations.sort();
    let expected = [
        ("createAlertRule", "create_alert_rule"),
        ("listAlertRules", "list_alert_rules"),
        ("listAlertSinks", "list_alert_sinks"),
        ("listResearchAlerts", "list_research_alerts"),
        ("markResearchAlertRead", "mark_research_alert_read"),
        ("retryAlertDelivery", "retry_alert_delivery"),
        ("setAlertRuleState", "set_alert_rule_state"),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(one, two)| ((*one).to_owned(), (*two).to_owned()))
        .collect();
    assert_eq!(operations, expected);
}
