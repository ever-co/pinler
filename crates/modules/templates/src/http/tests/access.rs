// SPDX-License-Identifier: Apache-2.0
//! Who may call the operations, through the guard of the server, and that no workspace reaches the templates of another.

use std::collections::BTreeSet;

use ever_pinler_auth::Grants;
use ever_pinler_core::id::KeyId;
use ever_pinler_test_utils::operator_of;
use ever_pinler_workspaces_api::KeyScope;

use super::*;
use crate::access::permissions;

fn a_key(scope: KeyScope) -> Principal {
    let [acme, _] = two_workspaces();
    Principal {
        workspace: acme,
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([scope.name()]),
        },
    }
}

#[tokio::test]
async fn a_viewer_reads_and_an_editor_writes() {
    let bench = Bench::new().await;
    let made = bench.template("Spring").await;
    let one = format!("/{}", id_of(&made));
    let chosen = json!({ "templates": [made["id"]] });
    let name = json!({ "name": "Autumn", "kind": "step" });
    let from = json!({ "from": bench.other_project.uuid(), "templates": [made["id"]] });
    let reads = [
        (Method::GET, String::new(), None),
        (Method::GET, one.clone(), None),
        (Method::GET, "/fields".to_owned(), None),
        (Method::GET, format!("{one}/texts/de"), None),
        (Method::POST, format!("{one}/texts/de/check"), None),
        (Method::GET, format!("{one}/versions"), None),
        (Method::GET, format!("{one}/approval"), None),
    ];
    let writes = [
        (Method::POST, String::new(), Some(name)),
        (Method::PATCH, one.clone(), Some(json!({ "revision": 1 }))),
        (Method::POST, format!("{one}/copy"), None),
        (Method::PUT, format!("{one}/texts/de"), Some(json!({}))),
        (Method::DELETE, format!("{one}/texts/de?revision=1"), None),
        (Method::POST, format!("{one}/texts/de/try-links"), None),
        (Method::POST, format!("{one}/versions"), None),
        (Method::POST, format!("{one}/stop-asking"), Some(json!({}))),
        (Method::POST, "/copy-from".to_owned(), Some(from)),
        (Method::POST, "/archive".to_owned(), Some(chosen.clone())),
        (Method::POST, "/restore".to_owned(), Some(chosen)),
        (Method::DELETE, one, None),
    ];
    let callers = [
        (works_as(&maria(), Role::Viewer), false),
        (a_key(KeyScope::Read), false),
        (works_as(&maria(), Role::Editor), true),
        (a_key(KeyScope::Research), true),
    ];
    for (caller, writer) in callers {
        let asked = reads.iter().map(|step| (step, true));
        let asked = asked.chain(writes.iter().map(|step| (step, writer)));
        for ((method, path, body), allowed) in asked {
            let sent = request(bench.project, method.clone(), path, body.clone());
            let grants = Grants::new(KeyScope::declared(), permissions());
            let answer = bench
                .host
                .send_guarded(&TemplatesModule, grants, Some(&caller), sent);
            let (status, answer) = answer_of(answer.await).await;
            let refused = status == StatusCode::FORBIDDEN;
            assert_eq!(refused, !allowed, "{method} {path} {caller:?}: {answer}");
        }
    }
}

/// The guard stands before the operation, so nobody of these learns whether the template is there.
#[tokio::test]
async fn a_program_reads_where_a_person_approves_and_a_visitor_signs_up() {
    let bench = Bench::new().await;
    let made = bench.template("Spring").await;
    let one = format!("/{}", id_of(&made));
    let page = format!(
        "/projects/{}/campaigns/templates{one}/approve",
        bench.project.uuid()
    );
    let of = |caller: Caller| Principal {
        workspace: a_key(KeyScope::Read).workspace,
        caller,
    };
    let Caller::Account(person) = bench.writer.caller.clone() else {
        unreachable!("the writer has an account");
    };
    let visitor = Caller::Visitor {
        person,
        expires_at: None,
    };
    let callers = [
        (a_key(KeyScope::Research), "needs_person"),
        (of(Caller::OperatorKey), "needs_person"),
        (of(visitor), "ACCOUNT_REQUIRED"),
    ];
    let steps = [
        format!("{one}/approve"),
        format!("{one}/versions/{}/withdraw", Uuid::from_u128(9)),
    ];
    for (caller, code) in &callers {
        for path in &steps {
            let sent = request(bench.project, Method::POST, path, Some(json!({})));
            let grants = Grants::new(KeyScope::declared(), permissions());
            let answer = bench
                .host
                .send_guarded(&TemplatesModule, grants, Some(caller), sent);
            let (status, answer) = answer_of(answer.await).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {caller:?}: {answer}");
            assert_eq!(answer["code"], *code, "{path} {caller:?}: {answer}");
            let shown = answer["approveAt"].as_str().unwrap_or_default();
            assert_eq!(shown.ends_with(&page), *code == "needs_person", "{answer}");
        }
    }
}

/// The room belongs to all projects of a workspace, so its path names none.
#[tokio::test]
async fn whoever_writes_makes_room_and_whoever_reads_sees_it() {
    let bench = Bench::new().await;
    let callers = [
        (works_as(&maria(), Role::Viewer), 403),
        (a_key(KeyScope::Read), 403),
        (works_as(&maria(), Role::Editor), 409),
        (a_key(KeyScope::Research), 409),
    ];
    for (caller, makes_room) in callers {
        let grants = Grants::new(KeyScope::declared(), permissions());
        let host = &bench.host;
        let read = room::request(Method::GET, "room", None);
        let read = host.send_guarded(&TemplatesModule, grants.clone(), Some(&caller), read);
        assert_eq!(read.await.status(), StatusCode::OK, "{caller:?}");
        let none = Some(json!({ "versions": 1 }));
        let remove = room::request(Method::POST, "remove-old-versions", none);
        let remove = host.send_guarded(&TemplatesModule, grants, Some(&caller), remove);
        assert_eq!(remove.await.status().as_u16(), makes_room, "{caller:?}");
    }
}

#[tokio::test]
async fn another_workspace_finds_nothing() {
    let bench = Bench::new().await;
    let made = bench.template("Spring").await;
    let [_, birch] = two_workspaces();
    let stranger = operator_of(&birch);
    let one = format!("/{}", id_of(&made));
    for path in ["", one.as_str(), "/fields"] {
        let (status, _) = bench.call(&stranger, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
}
