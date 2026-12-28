// SPDX-License-Identifier: Apache-2.0
//! The notes about a person, and who may change them.

use ever_pinler_core::id::AssistantRunId;
use ever_pinler_core::principal::WorksFor;

use super::*;

#[tokio::test]
async fn a_note_belongs_to_whoever_wrote_it_and_an_owner_changes_each() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let path = of(BOATS, &format!("/{}/notes", id_of(&ines)));
    let (writer, other) = (editor(), somebody(2, Role::Editor));
    let text = json!({ "text": " Wants a plan two teams share " });
    let (status, note) = server.ask(&writer, Method::POST, &path, Some(text)).await;
    assert_eq!(status, StatusCode::CREATED, "{note}");
    let expected = json!({
        "id": note["id"],
        "text": "Wants a plan two teams share",
        "writtenBy": { "kind": "person", "name": "Person 1" },
        "writtenAt": "2026-03-02T09:00:00.000Z",
        "changedAt": null,
        "mayChange": true,
    });
    assert_eq!(note, expected);

    let one = of(
        BOATS,
        &format!("/notes/{}", note["id"].as_str().expect("an id")),
    );
    let (_, seen) = server.ask(&other, Method::GET, &path, None).await;
    assert_eq!(seen[0]["mayChange"], json!(false));
    for (method, body) in [
        (Method::PATCH, Some(json!({ "text": "Nothing" }))),
        (Method::DELETE, None),
    ] {
        let (status, refused) = server.ask(&other, method, &one, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(refused["code"], json!("not_your_note"));
    }
    server.later(Duration::HOUR);
    let owner = somebody(3, Role::Owner);
    let text = json!({ "text": "Wants a plan for two teams" });
    let (status, changed) = server.ask(&owner, Method::PATCH, &one, Some(text)).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["changedAt"], json!("2026-03-02T10:00:00.000Z"));
    assert_eq!(changed["writtenBy"]["name"], json!("Person 1"));
    let (status, _) = server.ask(&writer, Method::DELETE, &one, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(server.get(&path).await, json!([]));
    let (status, _) = server.ask(&writer, Method::DELETE, &one, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// What an assistant wrote never stands under the name of the person it worked for.
#[tokio::test]
async fn a_note_and_a_value_of_an_assistant_say_that_it_wrote_them() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let at = |rest: &str| of(BOATS, &format!("/{}/{rest}", id_of(&ines)));
    let Caller::Account(works_for) = editor().caller else {
        panic!("an editor has an account");
    };
    let assistant = Principal {
        caller: Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(8)),
            works_for: WorksFor::Account(works_for),
        },
        ..editor()
    };
    let text = Some(json!({ "text": "Wants a plan two teams share" }));
    let notes = at("notes");
    let written = server.ask(&assistant, Method::POST, &notes, text);
    let (status, note) = written.await;
    assert_eq!(status, StatusCode::CREATED, "{note}");
    let wrote = json!({ "kind": "assistant", "name": null });
    assert_eq!(note["writtenBy"], wrote);

    let role = json!({ "facts": [{ "name": "people.role", "value": "Press" }] });
    let facts = at("facts");
    let saved = server.ask(&assistant, Method::PUT, &facts, Some(role));
    let (status, known) = saved.await;
    assert_eq!(status, StatusCode::OK, "{known}");
    let mut facts = known["facts"].as_array().expect("the facts").iter();
    let role = facts.find(|fact| fact["name"] == "people.role");
    let role = role.expect("the role");
    assert_eq!(role["seen"]["kind"], "typed");
    assert_eq!(role["seen"]["by"], wrote);

    let seen = server.get(&notes).await;
    assert_eq!(seen[0]["mayChange"], json!(false), "it is not their note");
}

/// The answer offers a change only to somebody whose change is not refused.
#[tokio::test]
async fn whoever_only_reads_by_now_changes_no_note_of_their_own() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let path = of(BOATS, &format!("/{}/notes", id_of(&ines)));
    let (status, note) = server.post(&path, json!({ "text": "Hello" })).await;
    assert_eq!(status, StatusCode::CREATED, "{note}");
    let one = note["id"].as_str().expect("an id");
    let one = of(BOATS, &format!("/notes/{one}"));
    let viewer = somebody(1, Role::Viewer);
    let Caller::Account(person) = editor().caller else {
        panic!("an editor has an account");
    };
    let visitor = Principal {
        caller: Caller::Visitor {
            person,
            expires_at: None,
        },
        ..editor()
    };
    for (caller, may_change) in [(editor(), true), (viewer, false), (visitor, false)] {
        let (status, notes) = server.ask(&caller, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{notes}");
        assert_eq!(notes[0]["mayChange"], json!(may_change));
        if !may_change {
            let (status, _) = server.ask(&caller, Method::DELETE, &one, None).await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
    }
}

#[tokio::test]
async fn a_note_needs_words_and_the_newest_comes_first() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let path = of(BOATS, &format!("/{}/notes", id_of(&ines)));
    for (text, sentence) in [
        (" ".to_owned(), "must hold some words"),
        ("x".repeat(5_001), "must be at most 5000 characters"),
    ] {
        let (status, refused) = server.post(&path, json!({ "text": text })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(wrong(&refused), [("text", sentence)]);
    }
    for text in ["first", "second", "third"] {
        let (status, _) = server.post(&path, json!({ "text": text })).await;
        assert_eq!(status, StatusCode::CREATED);
        server.later(Duration::MINUTE);
    }
    let texts = |notes: &Value| -> Vec<String> {
        let notes = notes.as_array().expect("a list").iter();
        let texts = notes.filter_map(|note| note["text"].as_str());
        texts.map(str::to_owned).collect()
    };
    let notes = server.get(&format!("{path}?limit=2")).await;
    assert_eq!(texts(&notes), ["third", "second"]);
    let notes = server.get(&format!("{path}?limit=2&offset=2")).await;
    assert_eq!(texts(&notes), ["first"]);
}

/// What is written about a company is about nobody who works there.
#[tokio::test]
async fn a_company_has_notes_of_its_own() {
    let server = server().await;
    let ines = server
        .add(BOATS, a_customer("ines@birch.example.com"))
        .await;
    let birch = ines["person"]["workplace"]["id"].as_str().expect("an id");
    let path = of_companies(BOATS, &format!("/{birch}/notes"));
    let text = json!({ "text": "Buys in spring" });
    let (status, note) = server.post(&path, text).await;
    assert_eq!(status, StatusCode::CREATED, "{note}");
    assert_eq!(server.get(&path).await, json!([note]));
    let about_her = of(BOATS, &format!("/{}/notes", id_of(&ines)));
    assert_eq!(server.get(&about_her).await, json!([]));

    let one = note["id"].as_str().expect("an id");
    let one = of(BOATS, &format!("/notes/{one}"));
    let other = somebody(2, Role::Editor);
    let text = Some(json!({ "text": "Buys in May" }));
    let changed = server.ask(&other, Method::PATCH, &one, text.clone()).await;
    assert_eq!(changed.0, StatusCode::FORBIDDEN);
    let (status, changed) = server.ask(&editor(), Method::PATCH, &one, text).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["text"], json!("Buys in May"));
    let (status, _) = server.ask(&editor(), Method::DELETE, &one, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(server.get(&path).await, json!([]));

    let there = of_companies(TOOLS, &format!("/{birch}/notes"));
    let body = Some(json!({ "text": "Hello" }));
    for (method, body) in [(Method::GET, None), (Method::POST, body)] {
        let (status, refused) = server.ask(&editor(), method, &there, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(refused["message"], json!("Company was not found."));
    }
}

/// The id of a note of another project answers like one that never was.
#[tokio::test]
async fn no_project_reads_the_notes_of_another() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let here = of(BOATS, &format!("/{}/notes", id_of(&ines)));
    let (_, note) = server.post(&here, json!({ "text": "Ours" })).await;
    let there = server.add(TOOLS, a_customer("ines@example.com")).await;
    let there = of(TOOLS, &format!("/{}/notes", id_of(&there)));
    assert_eq!(server.get(&there).await, json!([]));
    let one = of(
        TOOLS,
        &format!("/notes/{}", note["id"].as_str().expect("an id")),
    );
    let owner = somebody(3, Role::Owner);
    let (status, refused) = server.ask(&owner, Method::DELETE, &one, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refused["message"], json!("Note was not found."));
    assert_eq!(server.get(&here).await[0]["text"], json!("Ours"));
}
