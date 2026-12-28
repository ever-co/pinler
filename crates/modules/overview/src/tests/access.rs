// SPDX-License-Identifier: Apache-2.0
//! Who reads the two operations: everybody who works in the workspace, a key that reads and whoever looks at the demo,
//! each through the guard of the server; nobody with a link of one record, and nobody the projects of another workspace.

use std::collections::BTreeSet;

use axum::http::StatusCode;
use ever_pinler_auth::Grants;
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::name::{LinkKind, ScopeName};
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use ever_pinler_workspaces_api::KeyScope;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{FOREIGN, PROJECT, Server, answer_of, get, overview_path};
use crate::OverviewModule;

fn grants() -> Grants {
    Grants::new(KeyScope::declared(), Vec::new())
}

/// Somebody who works in the first workspace.
fn as_caller(caller: Caller) -> Principal {
    let [acme, _] = two_workspaces();
    Principal {
        caller,
        ..operator_of(&acme)
    }
}

fn a_person(role: Role) -> Person {
    let [_, birch] = two_workspaces();
    Person {
        id: PersonId(Uuid::from_u128(9)),
        own_workspace: birch.id,
        role,
    }
}

fn a_key(scopes: impl IntoIterator<Item = ScopeName>) -> Caller {
    Caller::IntegrationKey {
        id: KeyId(Uuid::from_u128(7)),
        scopes: scopes.into_iter().collect::<BTreeSet<_>>(),
    }
}

async fn guarded(server: &Server, caller: Option<&Principal>, path: &str) -> (StatusCode, Value) {
    let host = &server.host;
    let answer = host.send_guarded(&OverviewModule, grants(), caller, get(path));
    answer_of(answer.await).await
}

#[tokio::test]
async fn every_member_a_reading_key_and_the_demo_read_both() {
    let server = Server::whole().await;
    let visitor = Caller::Visitor {
        person: a_person(Role::Owner),
        expires_at: None,
    };
    let demo = Caller::DemoRole {
        id: "founder".to_owned(),
    };
    let in_a_browser = [
        Caller::LocalOwner,
        Caller::Account(a_person(Role::Owner)),
        Caller::Account(a_person(Role::Editor)),
        Caller::Account(a_person(Role::Viewer)),
        visitor,
        demo,
    ];
    let by_key = [
        Caller::OperatorKey,
        a_key([KeyScope::Read.name()]),
        a_key([KeyScope::Research.name()]),
    ];
    for path in [&overview_path(PROJECT), "/v1/portfolio"] {
        for caller in in_a_browser.iter().chain(&by_key) {
            let (status, answer) = guarded(&server, Some(&as_caller(caller.clone())), path).await;
            assert_eq!(status, StatusCode::OK, "{path} for {caller:?}: {answer}");
        }
        for caller in &in_a_browser {
            let caller = as_caller(caller.clone());
            let asked = get(path);
            let page = server
                .host
                .send_from_page(&OverviewModule, grants(), Some(&caller), asked);
            let (status, answer) = answer_of(page.await).await;
            assert_eq!(
                status,
                StatusCode::OK,
                "{path} in a page for {caller:?}: {answer}"
            );
        }
    }
}

#[tokio::test]
async fn a_link_a_key_without_the_scope_and_nobody_are_refused() {
    let server = Server::whole().await;
    let link = Caller::PublicLink {
        kind: LinkKind::from_static("report"),
        record: PROJECT.0,
    };
    let callers = [
        (None, StatusCode::UNAUTHORIZED),
        (Some(as_caller(link)), StatusCode::UNAUTHORIZED),
        (Some(as_caller(a_key([]))), StatusCode::FORBIDDEN),
    ];
    for path in [&overview_path(PROJECT), "/v1/portfolio"] {
        for (caller, expected) in &callers {
            let (status, answer) = guarded(&server, caller.as_ref(), path).await;
            assert_eq!(status, *expected, "{path} for {caller:?}: {answer}");
        }
    }
    assert_eq!(server.host.reached(), None, "no handler ran");
}

/// Each workspace reads its own project and not the other's, although both hold the same measurements.
#[tokio::test]
async fn a_workspace_reads_nothing_of_another() {
    let server = Server::whole().await;
    for (workspace, own, other) in [(0, PROJECT, FOREIGN), (1, FOREIGN, PROJECT)] {
        let caller = operator_of(&two_workspaces()[workspace]);
        let (status, answer) = guarded(&server, Some(&caller), &overview_path(own)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(answer["now"]["clicks"], 10);
        let (status, refused) = guarded(&server, Some(&caller), &overview_path(other)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
        let (status, all) = guarded(&server, Some(&caller), "/v1/portfolio?days=7").await;
        assert_eq!(status, StatusCode::OK);
        let listed = all["projects"].as_array().expect("a list");
        let listed: Vec<&Value> = listed.iter().map(|one| &one["projectId"]).collect();
        assert_eq!(listed, [&json!(own)]);
    }
}
