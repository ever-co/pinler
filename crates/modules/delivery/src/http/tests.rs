// SPDX-License-Identifier: Apache-2.0
//! What somebody gets from the operations, against the tables and through the guard of the server. Everybody in it is made
//! up.

mod access;
mod elsewhere;
mod list;
mod settings;

use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::KeyId;
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace};
use ever_pinler_delivery_api::EntryReason;
use ever_pinler_delivery_api::testing::conformance::Bench as _;
use ever_pinler_identity_api::testing::person as member;
use ever_pinler_module_api::Module as _;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::DeliveryModule;
use crate::blocks::tests::kept::{Desk, by_address, entry};

/// Two projects of one workspace, and what they noted.
struct Server {
    desk: Desk,
    boats: ProjectId,
    tents: ProjectId,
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

fn owner() -> Principal {
    somebody(1, Role::Owner)
}

fn editor() -> Principal {
    somebody(2, Role::Editor)
}

fn key_with(scopes: &[&'static str]) -> Principal {
    let scopes = scopes.iter().map(|scope| ScopeName::from_static(scope));
    Principal {
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from_iter(scopes),
        },
        ..owner()
    }
}

/// An operation on the list of a project.
fn of(project: ProjectId, rest: &str) -> String {
    format!("/v1/projects/{}/do-not-write{rest}", project.uuid())
}

/// An operation on the mail of a project.
fn mail_of(project: ProjectId, rest: &str) -> String {
    format!("/v1/projects/{}/delivery{rest}", project.uuid())
}

/// The members of each line that are asked for.
fn lines<const N: usize>(page: &Value, members: [&str; N]) -> Vec<[Value; N]> {
    let entries = page["entries"].as_array().expect("entries");
    let line = |entry: &Value| members.map(|member| entry[member].clone());
    entries.iter().map(line).collect()
}

fn addresses(page: &Value) -> Vec<String> {
    let lines = lines(page, ["address"]);
    let text = |[address]: &[Value; 1]| address.as_str().unwrap_or("nobody").to_owned();
    lines.iter().map(text).collect()
}

impl Server {
    async fn new() -> Self {
        let desk = Desk::new().await;
        for number in 1..=3 {
            desk.bench.neighbours.identity.add_person(member(number));
        }
        Self {
            boats: desk.boats,
            tents: desk.bench.site(&desk.acme, "tents.test"),
            desk,
        }
    }

    async fn ask(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let request = Request::builder().method(method).uri(path);
        let request = if body.is_null() {
            request.body(Body::empty())
        } else {
            request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
        };
        let grants = Grants::new(DeliveryModule.scopes(), DeliveryModule.permissions());
        let request = request.expect("a request");
        let host = &self.desk.bench.host;
        let answer = host.send_guarded(&DeliveryModule, grants, Some(caller), request);
        let answer = answer.await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 10_000_000).await;
        let body = body.expect("a body");
        (status, serde_json::from_slice(&body).expect("JSON"))
    }

    /// The same as a post of an editor, who gets an answer.
    async fn post(&self, path: &str, body: Value) -> Value {
        self.post_as(&editor(), path, body).await
    }

    async fn post_as(&self, caller: &Principal, path: &str, body: Value) -> Value {
        let (status, answer) = self.ask(caller, Method::POST, path, body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    async fn search(&self, project: ProjectId, wanted: Value) -> Value {
        self.post(&of(project, "/search"), wanted).await
    }

    /// Puts these on the list of the workspace, by hand.
    async fn put_on(&self, project: ProjectId, entries: &[&str]) -> Value {
        let body = json!({ "entries": entries, "level": "workspace" });
        self.post(&of(project, ""), body).await
    }

    /// Notes what somebody did, as a mail or an answer of theirs would.
    async fn noted(&self, project: ProjectId, address: &str, reason: EntryReason) {
        let who = by_address(address);
        self.desk.add(entry(project, who, reason)).await;
    }

    /// Somebody a project knows.
    async fn knows(&self, project: ProjectId, addresses: &[&str]) {
        let people = self
            .desk
            .bench
            .add_person(&self.desk.acme, project, addresses);
        people.await;
    }

    /// What an owner names to lift the entry of this address.
    async fn cause_of(&self, project: ProjectId, address: &str) -> String {
        let page = self.search(project, json!({ "search": address })).await;
        let id = page["entries"][0]["causes"][0]["id"].as_str();
        id.expect("a cause").to_owned()
    }
}

fn workspace() -> Workspace {
    let [acme, _] = two_workspaces();
    acme
}
