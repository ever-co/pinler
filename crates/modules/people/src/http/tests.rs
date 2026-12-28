// SPDX-License-Identifier: Apache-2.0
//! What a member of a workspace gets from the operations, against the tables and through the guard of the server, with a
//! project service without a database. Everybody in it is made up.

mod access;
mod career;
mod companies;
mod duplicates;
mod facts;
mod fields;
mod list;
mod merges;
mod notes;
mod person;
mod tags;
mod twin;

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::KeyId;
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_identity_api::People as Members;
use ever_pinler_identity_api::testing::{FakeIdentity, person as member};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::named;
use crate::PeopleModule;
use crate::known::tests::hosted;

/// The first project of the first workspace.
const BOATS: Uuid = Uuid::from_u128(0xA1E7);
/// Its second one.
const TOOLS: Uuid = Uuid::from_u128(0xA1E8);
/// The project of the second workspace.
const ELSEWHERE: Uuid = Uuid::from_u128(0xB1E7);

struct Server {
    _database: TestDatabase,
    host: TestHost,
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

async fn server() -> Server {
    let (database, host) = hosted(ever_pinler_db::testing::Role::Runtime).await;
    with_projects(database, host)
}

fn with_projects(database: TestDatabase, host: TestHost) -> Server {
    let identity = Arc::new(FakeIdentity::new());
    for number in 1..=3 {
        identity.add_person(member(number));
    }
    let projects = FakeProjects::new(Arc::clone(&identity) as _);
    projects.add(project(BOATS, 0));
    projects.add(project(TOOLS, 0));
    projects.add(project(ELSEWHERE, 1));
    let host = host
        .offer::<dyn Projects>(Arc::new(projects))
        .offer::<dyn Members>(identity);
    Server {
        _database: database,
        host,
    }
}

/// A member of the first workspace, one of the three the server knows.
fn somebody(number: u32, role: Role) -> Principal {
    let [acme, _] = two_workspaces();
    let person = Person {
        id: member(number).id,
        own_workspace: acme.id,
        role,
    };
    Principal {
        workspace: acme,
        caller: Caller::Account(person),
    }
}

fn editor() -> Principal {
    somebody(1, Role::Editor)
}

fn key_with(scopes: &[&'static str]) -> Principal {
    let scopes = scopes
        .iter()
        .map(|scope| ever_pinler_core::name::ScopeName::from_static(scope));
    Principal {
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from_iter(scopes),
        },
        ..operator_of(&two_workspaces()[0])
    }
}

fn of(project: Uuid, rest: &str) -> String {
    format!("/v1/projects/{project}/people{rest}")
}

fn of_companies(project: Uuid, rest: &str) -> String {
    format!("/v1/projects/{project}/companies{rest}")
}

/// An address and how the person is known, which is enough to add them.
fn a_customer(address: &str) -> Value {
    json!({ "address": address, "source": { "basis": "customer" } })
}

/// The path and the sentence of everything that is wrong.
fn wrong(refused: &Value) -> Vec<(&str, &str)> {
    let errors = refused["errors"].as_array().expect("what is wrong");
    let errors = errors.iter();
    let errors = errors.map(|one| (one["path"].as_str(), one["message"].as_str()));
    errors
        .map(|(path, message)| (path.expect("a path"), message.expect("a sentence")))
        .collect()
}

impl Server {
    async fn ask(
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
        let grants = Grants::new(PeopleModule.scopes(), PeopleModule.permissions());
        let answer = self
            .host
            .send_guarded(&PeopleModule, grants, Some(caller), request)
            .await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 10_000_000).await;
        let body = body.expect("a body");
        let value = if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).expect("JSON")
        };
        (status, value)
    }

    /// The same for an editor, who gets an answer.
    async fn get(&self, path: &str) -> Value {
        let (status, answer) = self.ask(&editor(), Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.ask(&editor(), Method::POST, path, Some(body)).await
    }

    /// Adds somebody and gives what the project knows about them.
    async fn add(&self, project: Uuid, person: Value) -> Value {
        let (status, added) = self.post(&of(project, ""), person).await;
        assert_eq!(status, StatusCode::OK, "{added}");
        added
    }

    /// Adds a company and gives what the project knows about it.
    async fn add_company(&self, project: Uuid, company: Value) -> Value {
        let (status, added) = self.post(&of_companies(project, ""), company).await;
        assert_eq!(status, StatusCode::OK, "{added}");
        added
    }

    /// Time goes by.
    fn later(&self, by: Duration) {
        self.host.clock().advance(by);
    }
}

/// Somebody who is known by a login alone, with the page about them there.
fn a_login(host: &str, link: &str) -> Value {
    let mut person = a_customer("birch@example.com");
    person["login"] = json!({ "host": host, "name": "birch", "link": link });
    person.as_object_mut().expect("a person").remove("address");
    person
}

/// What a person sees before their yes, read out of the answer of the tool that shows the record.
fn seen_by(decision: &Decision, input: &Value, answer: &Value) -> Vec<(String, Vec<String>)> {
    let seen = decision.seen(input, Some(answer)).into_iter();
    seen.map(|one| (one.label, one.values)).collect()
}

fn shows(expected: &[(&str, Vec<&str>)]) -> Vec<(String, Vec<String>)> {
    let owned = |values: &Vec<&str>| values.iter().map(|value| (*value).to_owned()).collect();
    let expected = expected.iter();
    expected
        .map(|(label, values)| ((*label).to_owned(), owned(values)))
        .collect()
}

fn id_of(added: &Value) -> &str {
    added["person"]["id"].as_str().expect("an id")
}

fn company_of(added: &Value) -> &str {
    added["company"]["id"].as_str().expect("an id")
}
