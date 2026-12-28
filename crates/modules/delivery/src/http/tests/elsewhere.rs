// SPDX-License-Identifier: Apache-2.0
//! What a project learns of what another one noted: that somebody gets no mail and why, for people it knows itself.

use super::*;

#[tokio::test]
async fn a_no_of_another_project_is_listed_only_for_whom_this_one_knows() {
    let server = Server::new().await;
    server.knows(server.boats, &["ines@example.com"]).await;
    server
        .noted(server.boats, "ines@example.com", EntryReason::Complaint)
        .await;
    server
        .noted(
            server.boats,
            "ines@example.com",
            EntryReason::NotThisProduct,
        )
        .await;
    server.put_on(server.boats, &["acme.example"]).await;
    for wanted in [
        json!({}),
        json!({ "search": "ines@example.com" }),
        json!({ "search": "ines" }),
    ] {
        let page = server.search(server.tents, wanted).await;
        assert_eq!(page, json!({ "entries": [], "next": null }));
    }
    let body = json!({ "addresses": ["ines@example.com", "mia@acme.example"] });
    let answer = server.post(&of(server.tents, "/check"), body).await;
    for (one, reason) in [(0, "complaint"), (1, "manual")] {
        let answer = &answer["answers"][one];
        assert_eq!(
            (&answer["newsletters"], &answer["letters"]),
            (&json!(false), &json!(false))
        );
        let [because] = answer["reasons"].as_array().expect("reasons").as_slice() else {
            panic!("one reason: {answer}");
        };
        assert_eq!(because["reason"], reason);
        assert_eq!(
            (&because["here"], &because["since"]),
            (&json!(false), &Value::Null)
        );
    }

    server.knows(server.tents, &["ines@example.com"]).await;
    for wanted in [
        json!({}),
        json!({ "search": "ines@example.com" }),
        json!({ "search": "INES" }),
    ] {
        let page = server.search(server.tents, wanted).await;
        let expected = json!({
            "id": null,
            "address": "ines@example.com",
            "otherAddresses": [],
            "company": false,
            "personId": null,
            "level": "workspace",
            "audienceId": null,
            "reason": "complaint",
            "sentence": "Marked a mail as spam.",
            "liftedBy": "owner",
            "onlyThisProject": false,
            "causes": [],
        });
        assert_eq!(page, json!({ "entries": [expected], "next": null }));
    }
    // What it cannot say of them it does not say, and what it noted itself it does not say twice.
    for wanted in [
        json!({ "source": "hand" }),
        json!({ "from": "2020-01-01" }),
        json!({ "lifted": true }),
    ] {
        let page = server.search(server.tents, wanted).await;
        assert_eq!(addresses(&page).len(), 0);
    }
    server
        .noted(server.tents, "ines@example.com", EntryReason::Complaint)
        .await;
    let page = server.search(server.tents, json!({})).await;
    let [entry] = page["entries"].as_array().expect("entries").as_slice() else {
        panic!("one entry: {page}");
    };
    assert_eq!(entry["causes"].as_array().expect("causes").len(), 1);
}

/// Who noted it, when and with which words is as little seen as which project it was.
#[tokio::test]
async fn two_ways_in_which_another_project_noted_somebody_look_the_same() {
    let mut seen = Vec::new();
    for is_other in [false, true] {
        let server = Server::new().await;
        let mut by = server.boats;
        if is_other {
            by = server.desk.bench.site(&workspace(), "kites.test");
            server.knows(by, &["ines@example.com"]).await;
        }
        server.knows(server.tents, &["ines@example.com"]).await;
        server
            .put_on(by, &["ines@example.com", "acme.example"])
            .await;
        if is_other {
            server.put_on(server.boats, &["ines@example.com"]).await;
        }
        let tents = server.tents;
        let body =
            json!({ "addresses": ["ines@example.com", "mia@acme.example", "eva@example.com"] });
        let project = tents.uuid().to_string();
        let answers = [
            server.post(&of(tents, "/check"), body).await,
            server.search(tents, json!({})).await,
            server
                .search(tents, json!({ "search": "ines@example.com" }))
                .await,
            server
                .put_on(tents, &["ines@example.com", "eva@example.com"])
                .await,
        ];
        seen.push(json!(answers).to_string().replace(&project, "tents"));
    }
    assert_eq!(seen[0], seen[1]);
}

#[tokio::test]
async fn the_people_of_other_projects_go_on_behind_the_own_entries() {
    let server = Server::new().await;
    let known: Vec<String> = (0..7)
        .map(|one| format!("person{one}@example.com"))
        .collect();
    let known: Vec<&str> = known.iter().map(String::as_str).collect();
    server.put_on(server.boats, &known).await;
    let strangers: Vec<String> = (0..40)
        .map(|one| format!("stranger{one}@example.com"))
        .collect();
    let strangers: Vec<&str> = strangers.iter().map(String::as_str).collect();
    server.put_on(server.boats, &strangers).await;
    for address in &known {
        server.knows(server.tents, &[address]).await;
    }
    server
        .put_on(server.tents, &["own1@example.com", "own2@example.com"])
        .await;
    let mut found = Vec::new();
    let mut wanted = json!({ "limit": 2 });
    loop {
        let page = server.search(server.tents, wanted.clone()).await;
        let some = addresses(&page);
        assert!(some.len() <= 2, "{page}");
        found.extend(some);
        if page["next"].is_null() {
            break;
        }
        wanted["after"] = page["next"].clone();
    }
    assert!(found[..2].iter().all(|address| address.starts_with("own")));
    let mut rest = found[2..].to_vec();
    rest.sort();
    assert_eq!(rest, known);
}

#[tokio::test]
async fn only_an_owner_sees_the_entries_of_every_project() {
    let server = Server::new().await;
    server.put_on(server.boats, &["ines@example.com"]).await;
    server
        .noted(server.boats, "ben@example.com", EntryReason::NotThisProduct)
        .await;
    let path = of(server.tents, "/search");
    let every = json!({ "allProjects": true });
    let page = server.post_as(&owner(), &path, every.clone()).await;
    let mut found = addresses(&page);
    found.sort();
    assert_eq!(found, ["ben@example.com", "ines@example.com"]);
    for caller in [editor(), key_with(&["delivery.write"])] {
        let (status, answer) = server
            .ask(&caller, Method::POST, &path, every.clone())
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(
            answer["message"],
            "Only an owner sees the entries of all projects."
        );
    }
}

/// While projects are separate clients, one hears nothing of a complaint that came to another one.
#[tokio::test]
async fn a_separate_client_lists_nothing_that_holds_for_another_one_alone() {
    let server = Server::new().await;
    server.desk.bench.separate_clients(&workspace(), true).await;
    server
        .knows(server.tents, &["ines@example.com", "dead@example.com"])
        .await;
    for (address, reason) in [
        ("ines@example.com", EntryReason::Complaint),
        ("dead@example.com", EntryReason::HardBounce),
    ] {
        server.noted(server.boats, address, reason).await;
    }
    let page = server.search(server.tents, json!({})).await;
    assert_eq!(addresses(&page), ["dead@example.com"]);
    let page = server
        .search(server.boats, json!({ "search": "ines" }))
        .await;
    assert_eq!(page["entries"][0]["onlyThisProject"], true);
    server
        .desk
        .bench
        .separate_clients(&workspace(), false)
        .await;
    let page = server.search(server.tents, json!({})).await;
    assert_eq!(addresses(&page).len(), 2);
}
