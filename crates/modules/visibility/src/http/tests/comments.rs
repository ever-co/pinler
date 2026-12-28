// SPDX-License-Identifier: Apache-2.0
//! Comments: written on a prompt or an answer, handed to a member, done, and taken away by whoever wrote them or by an
//! owner.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::KeyId;
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_identity_api::testing::{FakeIdentity, person, person_bound_to};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use ever_pinler_workspaces_api::{KeyScope, Memberships};
use serde_json::{Value, json};
use uuid::Uuid;

use super::Server;
use super::notices::told;
use crate::events::CommentAsks;

/// The owner of the workspace and an editor who joined it.
struct Team {
    server: Server,
    owner: Principal,
    editor: Principal,
}

fn signed_in(count: u32, role: Role) -> Principal {
    let [workspace, _] = two_workspaces();
    let card = person(count);
    Principal {
        caller: Caller::Account(Person {
            id: card.id,
            own_workspace: card.own_workspace.id,
            role,
        }),
        workspace,
    }
}

fn id_of(caller: &Principal) -> Uuid {
    caller.person().expect("a person").id.uuid()
}

async fn team() -> Team {
    let [workspace, _] = two_workspaces();
    let identity = FakeIdentity::new();
    identity.add_person(person_bound_to(1, &workspace));
    identity.add_person(person(2));
    let members = FakeWorkspaces::new(Arc::new(identity));
    members.add_member(person(2).id, &workspace, Role::Editor, TEST_NOW);
    let mut server = super::server().await;
    server.host = server.host.offer::<dyn Memberships>(Arc::new(members));
    Team {
        server,
        owner: signed_in(1, Role::Owner),
        editor: signed_in(2, Role::Editor),
    }
}

impl Team {
    async fn write(&self, body: Value) -> (StatusCode, Value) {
        let sent = Some(body);
        self.server
            .send(&self.owner, Method::POST, "/comments", sent)
            .await
    }

    async fn list(&self, query: &str) -> Vec<Value> {
        let path = format!("/comments?{query}");
        let (status, listed) = self
            .server
            .send(&self.owner, Method::GET, &path, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed["comments"].as_array().expect("comments").clone()
    }

    fn asked(&self) -> Vec<Uuid> {
        let asks = told::<CommentAsks>(&self.server);
        asks.into_iter().map(|one| one.person).collect()
    }
}

#[tokio::test]
async fn a_comment_asks_for_a_member_and_stays_open_until_it_is_done() {
    let team = team().await;
    let prompt = team.server.setup.prompt;
    let (owner, editor) = (id_of(&team.owner), id_of(&team.editor));
    let (status, written) = team
        .write(json!({
            "subjectKind": "prompt",
            "subjectId": prompt,
            "body": " Could you check this one? ",
            "mentions": [owner, editor],
            "assigneeId": editor,
            "dueOn": "2026-04-01",
        }))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{written}");
    assert_eq!(written["body"], "Could you check this one?");
    assert_eq!(written["author"]["name"], "Person 1");
    assert_eq!(written["assignee"]["name"], "Person 2");
    assert_eq!(
        (&written["dueOn"], &written["yours"]),
        (&json!("2026-04-01"), &json!(true))
    );
    assert!(written["question"].is_string(), "{written}");
    assert_eq!(team.asked(), [editor], "once, and not the writer");

    let id = written["id"].as_str().expect("an id");
    let of_the_prompt = format!("subjectKind=prompt&subjectId={prompt}");
    let ids =
        |rows: Vec<Value>| -> Vec<Value> { rows.iter().map(|one| one["id"].clone()).collect() };
    assert_eq!(ids(team.list(&of_the_prompt).await), [id]);
    let everything = ids(team.list("").await);
    assert_eq!(everything.len(), 2, "and the one on an answer");
    let open = ids(team.list("open=true").await);
    assert_eq!(open, [id], "the other one asks nobody for anything");

    let path = format!("/comments/{id}");
    let done = json!({ "body": "Could you check this one?", "assigneeId": editor, "dueOn": null, "done": true });
    let (status, changed) = team
        .server
        .send(&team.editor, Method::PUT, &path, Some(done))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert!(changed["doneAt"].is_string(), "{changed}");
    assert_eq!(
        (&changed["dueOn"], &changed["yours"]),
        (&json!(null), &json!(false))
    );
    let open = ids(team.list("open=true").await);
    assert_eq!(
        open,
        [Value::Null; 0],
        "it is done, and the other one asks nobody"
    );
    assert_eq!(team.list("").await.len(), 2, "it is still there");
    assert_eq!(team.asked().len(), 1, "nobody is asked twice");
}

#[tokio::test]
async fn the_words_of_a_comment_belong_to_whoever_wrote_it() {
    let team = team().await;
    let prompt = team.server.setup.prompt;
    let (_, written) = team
        .write(json!({ "subjectKind": "prompt", "subjectId": prompt, "body": "Mine" }))
        .await;
    let path = format!("/comments/{}", written["id"].as_str().expect("an id"));
    let other = json!({ "body": "Not mine", "assigneeId": null, "dueOn": null, "done": false });
    let sent = async |caller, method, body| team.server.send(caller, method, &path, body).await.0;
    let status = sent(&team.editor, Method::PUT, Some(other.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        sent(&team.editor, Method::DELETE, None).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        sent(&team.owner, Method::PUT, Some(other)).await,
        StatusCode::OK
    );
    let handed = json!({ "body": "Not mine", "assigneeId": id_of(&team.editor), "dueOn": null, "done": false });
    assert_eq!(
        sent(&team.owner, Method::PUT, Some(handed)).await,
        StatusCode::OK
    );
    assert_eq!(
        team.asked(),
        [id_of(&team.editor)],
        "whoever is new to it hears"
    );
    assert_eq!(
        sent(&team.owner, Method::DELETE, None).await,
        StatusCode::NO_CONTENT
    );
    let left = team.list("").await;
    assert_eq!(left.len(), 1, "the one on an answer stays: {left:?}");
}

/// A key another program writes with.
fn key(count: u128) -> Principal {
    let [workspace, _] = two_workspaces();
    Principal {
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(count)),
            scopes: BTreeSet::from([KeyScope::Research.name()]),
        },
        workspace,
    }
}

#[tokio::test]
async fn an_owner_takes_any_comment_away_and_changes_the_words_of_none() {
    let team = team().await;
    let prompt = team.server.setup.prompt;
    let sent =
        async |caller, method, path: &str, body| team.server.send(caller, method, path, body).await;
    let gone = signed_in(3, Role::Editor);
    for writer in [&team.editor, &gone, &key(7)] {
        let body = json!({ "subjectKind": "prompt", "subjectId": prompt, "body": "The password" });
        let (status, written) = sent(writer, Method::POST, "/comments", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{written}");
        assert_eq!(written["removable"], true, "its own");
        let id = written["id"].as_str().expect("an id");
        let listed = team.list("subjectKind=prompt").await;
        let seen = listed.iter().find(|one| one["id"] == id).expect("listed");
        assert_eq!(
            (&seen["yours"], &seen["removable"]),
            (&json!(false), &json!(true)),
            "{seen}"
        );
        let path = format!("/comments/{id}");
        let words = json!({ "body": "Mine", "assigneeId": null, "dueOn": null, "done": false });
        let (status, _) = sent(&team.owner, Method::PUT, &path, Some(words)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "words stay their writer's");
        let (status, _) = sent(&team.owner, Method::DELETE, &path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(team.list("subjectKind=prompt").await, [Value::Null; 0]);
    }
}

#[tokio::test]
async fn each_key_is_an_author_of_its_own() {
    let team = team().await;
    let prompt = team.server.setup.prompt;
    let (one, other) = (key(7), key(8));
    let sent =
        async |caller, method, path: &str, body| team.server.send(caller, method, path, body).await;
    let body = json!({ "subjectKind": "prompt", "subjectId": prompt, "body": "From a program" });
    let (status, written) = sent(&one, Method::POST, "/comments", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{written}");
    assert_eq!(
        (&written["author"], &written["byKey"], &written["yours"]),
        (&Value::Null, &json!(true), &json!(true)),
        "a key is nobody who left"
    );
    let path = format!("/comments/{}", written["id"].as_str().expect("an id"));
    let words = json!({ "body": "Changed", "assigneeId": null, "dueOn": null, "done": false });
    for caller in [&other, &team.editor] {
        let (status, _) = sent(caller, Method::PUT, &path, Some(words.clone())).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = sent(caller, Method::DELETE, &path, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (_, seen) = sent(&other, Method::GET, "/comments?subjectKind=prompt", None).await;
    assert_eq!(seen["comments"][0]["yours"], false, "{seen}");
    let (status, changed) = sent(&one, Method::PUT, &path, Some(words)).await;
    assert_eq!(
        (status, &changed["body"]),
        (StatusCode::OK, &json!("Changed"))
    );
    let (status, _) = sent(&one, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn half_a_filter_is_a_filter() {
    let team = team().await;
    let prompt = team.server.setup.prompt;
    let body = json!({ "subjectKind": "prompt", "subjectId": prompt, "body": "On a prompt" });
    assert_eq!(team.write(body).await.0, StatusCode::CREATED);
    let about = async |query: &str| -> Vec<Value> {
        let listed = team.list(query).await;
        listed
            .iter()
            .map(|one| one["subjectKind"].clone())
            .collect()
    };
    assert_eq!(about("").await, ["prompt", "answer"]);
    assert_eq!(about("subjectKind=answer").await, ["answer"]);
    assert_eq!(about(&format!("subjectId={prompt}")).await, ["prompt"]);
}

#[tokio::test]
async fn a_comment_that_does_not_fit_is_refused_and_asks_for_nobody() {
    let team = team().await;
    let prompt = team.server.setup.prompt;
    let stranger = person(9).id.uuid();
    let on =
        |id: Uuid, body: &str| json!({ "subjectKind": "prompt", "subjectId": id, "body": body });
    let mut to_a_stranger = on(prompt, "Look");
    to_a_stranger["mentions"] = json!([stranger]);
    let mut without_a_day = on(prompt, "Look");
    without_a_day["dueOn"] = json!("soon");
    for (body, expected) in [
        (on(prompt, "  "), StatusCode::UNPROCESSABLE_ENTITY),
        (to_a_stranger, StatusCode::UNPROCESSABLE_ENTITY),
        (without_a_day, StatusCode::UNPROCESSABLE_ENTITY),
        (on(stranger, "Look"), StatusCode::NOT_FOUND),
    ] {
        let (status, answer) = team.write(body).await;
        assert_eq!(status, expected, "{answer}");
    }
    assert!(team.asked().is_empty(), "nobody");
    let (status, _) = team
        .server
        .send(&team.owner, Method::GET, "/comments?cursor=x", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn the_comments_come_page_by_page_the_newest_first() {
    let team = team().await;
    let prompt = team.server.setup.prompt;
    for body in ["One", "Two"] {
        let sent = json!({ "subjectKind": "prompt", "subjectId": prompt, "body": body });
        assert_eq!(team.write(sent).await.0, StatusCode::CREATED);
    }
    let mut seen = Vec::new();
    let mut next = String::new();
    loop {
        let path = format!("/comments?limit=1&cursor={next}");
        let (_, page) = team
            .server
            .send(&team.owner, Method::GET, &path, None)
            .await;
        seen.push(page["comments"][0]["id"].clone());
        match page["next"].as_str() {
            Some(more) => next = more.to_owned(),
            None => break,
        }
    }
    let (_, listed) = team
        .server
        .send(&team.editor, Method::GET, "/comments", None)
        .await;
    let members = listed["members"].as_array().expect("members");
    let names: Vec<&str> = members
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(names, ["Person 1", "Person 2"], "who can be asked");
    let all = team.list("").await;
    let all: Vec<Value> = all.iter().map(|one| one["id"].clone()).collect();
    assert_eq!((seen.len(), seen), (3, all));
}
