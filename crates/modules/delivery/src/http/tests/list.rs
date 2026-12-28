// SPDX-License-Identifier: Apache-2.0
//! Adding, finding, asking and lifting.

use super::*;

const REASONED: &str = "They asked for it on the phone.";

#[tokio::test]
async fn a_pasted_list_comes_on_the_list_once() {
    let server = Server::new().await;
    let body = json!({
        "entries": [" Ines@Example.com ", "acme.example", "ines@example.com", "@birch.example"],
        "level": "project",
        "note": " Our partners. ",
    });
    let added = server.post(&of(server.boats, ""), body.clone()).await;
    assert_eq!(
        added,
        json!({ "added": 3, "alreadyThere": 1, "stopped": 0 })
    );
    let again = server.post(&of(server.boats, ""), body).await;
    assert_eq!(
        again,
        json!({ "added": 0, "alreadyThere": 4, "stopped": 0 })
    );

    let page = server.search(server.boats, json!({})).await;
    let mut found = lines(&page, ["address", "company", "reason", "level"]);
    found.sort_by_key(|line| line[0].to_string());
    let line = |address: &str, company: bool| {
        [
            json!(address),
            json!(company),
            json!("manual"),
            json!("project"),
        ]
    };
    let expected = [
        line("acme.example", true),
        line("birch.example", true),
        line("ines@example.com", false),
    ];
    assert_eq!(found, expected);
    let of_ines = server
        .search(server.boats, json!({ "search": "ines@" }))
        .await;
    let entry = &of_ines["entries"][0];
    assert_eq!(
        entry["sentence"],
        "Somebody here put this person on the list."
    );
    assert_eq!(entry["liftedBy"], "owner");
    let cause = &entry["causes"][0];
    assert_eq!(cause["id"], entry["id"]);
    assert_eq!(cause["note"], "Our partners.");
    assert_eq!(cause["source"], "hand");
    assert_eq!(
        cause["notedBy"],
        json!({ "kind": "person", "name": "Person 2" })
    );
    let elsewhere = server.search(server.tents, json!({})).await;
    assert_eq!(elsewhere, json!({ "entries": [], "next": null }));
}

#[tokio::test]
async fn what_is_neither_an_address_nor_a_domain_stops_the_whole_list() {
    let server = Server::new().await;
    let mut refused = Vec::new();
    for entries in [
        json!(["ines@example.com", "nobody"]),
        json!(["ines@example.com", "gmail.com"]),
        json!(["ines@example.com", "boats.test"]),
        json!([]),
    ] {
        let body = json!({ "entries": entries, "level": "workspace" });
        let path = of(server.boats, "");
        let (status, answer) = server.ask(&editor(), Method::POST, &path, body).await;
        refused.push((status.as_u16(), answer));
    }
    let [wrong, provider, own, nothing] = refused.as_slice() else {
        panic!("four answers");
    };
    assert_eq!(
        (wrong.0, &wrong.1["code"]),
        (400, &json!("validation_failed"))
    );
    let error = json!({ "path": "entries.1", "message": "must be an e-mail address or a domain" });
    assert_eq!(wrong.1["errors"], json!([error]));
    assert_eq!(
        (provider.0, &provider.1["code"]),
        (409, &json!("whole_provider"))
    );
    let sentence = "gmail.com belongs to millions of people. Add single addresses.";
    assert_eq!(provider.1["message"], sentence);
    assert_eq!((own.0, &own.1["code"]), (409, &json!("own_company")));
    let sentence = "This is your own domain. Test mails could not reach you.";
    assert_eq!(own.1["message"], sentence);
    assert!((400..500).contains(&nothing.0), "{nothing:?}");
    let page = server.search(server.boats, json!({})).await;
    assert_eq!(addresses(&page).len(), 0);
}

#[tokio::test]
async fn the_newest_comes_first_and_a_page_goes_on_where_the_last_one_ended() {
    let server = Server::new().await;
    let names = ["ada", "ben", "cleo", "dan", "eva"].map(|name| format!("{name}@example.com"));
    for name in &names {
        server.put_on(server.boats, &[name]).await;
        // The same said again by a mail is the second cause of one entry.
        server
            .noted(server.boats, name, EntryReason::Complaint)
            .await;
    }
    let mut found = Vec::new();
    let mut after = Value::Null;
    loop {
        let mut wanted = json!({ "limit": 3, "reason": "manual" });
        if !after.is_null() {
            wanted["after"] = after;
        }
        let page = server.search(server.boats, wanted).await;
        found.extend(addresses(&page));
        after = page["next"].clone();
        if after.is_null() {
            break;
        }
    }
    let mut newest_first = names.clone();
    newest_first.reverse();
    assert_eq!(found, newest_first);
    let path = of(server.boats, "/search");
    let wrong = json!({ "after": "ada" });
    let (status, answer) = server.ask(&editor(), Method::POST, &path, wrong).await;
    assert_eq!(
        (status.as_u16(), &answer["code"]),
        (422, &json!("invalid_cursor"))
    );
}

#[tokio::test]
async fn a_search_finds_by_every_word_a_person_has() {
    let server = Server::new().await;
    server
        .put_on(server.boats, &["ines@acme.example", "100%_x@example.com"])
        .await;
    server.put_on(server.boats, &["acme.example"]).await;
    server
        .noted(server.boats, "ben@example.com", EntryReason::NotThisProduct)
        .await;
    let cases = [
        (json!({ "search": "INES" }), vec!["ines@acme.example"]),
        (
            json!({ "search": "ines@acme.example" }),
            vec!["acme.example", "ines@acme.example"],
        ),
        (
            json!({ "search": "mia@acme.example" }),
            vec!["acme.example"],
        ),
        (json!({ "search": "%_x" }), vec!["100%_x@example.com"]),
        (json!({ "search": "%" }), vec!["100%_x@example.com"]),
        (
            json!({ "reason": "not-this-product" }),
            vec!["ben@example.com"],
        ),
        (json!({ "level": "project" }), vec!["ben@example.com"]),
        (json!({ "source": "record" }), vec![]),
        (
            json!({ "source": "hand", "level": "project" }),
            vec!["ben@example.com"],
        ),
        (json!({ "from": "2999-01-01" }), vec![]),
        (json!({ "to": "1999-01-01" }), vec![]),
        (json!({ "lifted": true }), vec![]),
    ];
    for (wanted, expected) in cases {
        let page = server.search(server.boats, wanted.clone()).await;
        let mut found = addresses(&page);
        found.sort();
        assert_eq!(found, expected, "{wanted}");
    }
}

#[tokio::test]
async fn an_erased_person_is_a_line_without_an_address() {
    let server = Server::new().await;
    server
        .noted(server.boats, "ines@example.com", EntryReason::Erased)
        .await;
    let page = server.search(server.boats, json!({})).await;
    let members = [
        "address",
        "reason",
        "liftedBy",
        "personId",
        "otherAddresses",
    ];
    let line = [
        Value::Null,
        json!("erased"),
        json!("nobody"),
        Value::Null,
        json!([]),
    ];
    assert_eq!(lines(&page, members), [line]);
    let sought = json!({ "search": "ines@example.com" });
    let page = server.search(server.boats, sought).await;
    assert_eq!(
        addresses(&page).len(),
        0,
        "an address leads to no erased person"
    );
    let body = json!({ "addresses": ["ines@example.com"] });
    let answer = server.post(&of(server.boats, "/check"), body).await;
    assert_eq!(
        answer["answers"][0]["letters"], false,
        "and still nobody writes to it"
    );
}

#[tokio::test]
async fn somebody_is_free_or_not_with_every_reason() {
    let server = Server::new().await;
    server.put_on(server.boats, &["acme.example"]).await;
    server
        .noted(server.boats, "ines@acme.example", EntryReason::Complaint)
        .await;
    server
        .noted(
            server.boats,
            "ben@example.com",
            EntryReason::NotThisAudience,
        )
        .await;
    let ask = async |more: Value| {
        let addresses = [
            "ines@acme.example",
            "ben@example.com",
            "eva@example.com",
            "nobody",
        ];
        let mut body = json!({ "addresses": addresses });
        if !more.is_null() {
            body["audienceId"] = more;
        }
        server.post(&of(server.boats, "/check"), body).await
    };
    let answers = ask(Value::Null).await;
    let short = |answers: &Value| -> Vec<Value> {
        let answers = answers["answers"].as_array().expect("answers");
        let one = |answer: &Value| {
            let reasons = answer["reasons"].as_array().expect("reasons");
            let reasons: Vec<&Value> = reasons.iter().map(|one| &one["reason"]).collect();
            json!([
                answer["address"],
                answer["newsletters"],
                answer["letters"],
                reasons
            ])
        };
        answers.iter().map(one).collect()
    };
    let expected = [
        json!(["ines@acme.example", false, false, ["complaint", "manual"]]),
        json!(["ben@example.com", true, false, ["not-this-audience"]]),
        json!(["eva@example.com", true, true, []]),
        json!(["nobody", false, false, ["no-address"]]),
    ];
    assert_eq!(short(&answers), expected);
    let company = &answers["answers"][0]["reasons"][1];
    assert_eq!(
        company["sentence"],
        "Somebody here put this company on the list."
    );
    let left = crate::blocks::tests::kept::NEWS.uuid();
    let answers = ask(json!(left)).await;
    assert_eq!(
        short(&answers)[1],
        json!(["ben@example.com", false, false, ["not-this-audience"]])
    );
}

#[tokio::test]
async fn an_owner_lifts_one_cause_with_a_reason() {
    let server = Server::new().await;
    server.put_on(server.boats, &["ines@example.com"]).await;
    server.put_on(server.tents, &["ines@example.com"]).await;
    let every = json!({ "allProjects": true });
    let page = server
        .post_as(&owner(), &of(server.boats, "/search"), every.clone())
        .await;
    let causes = page["entries"][0]["causes"].as_array().expect("causes");
    assert_eq!(
        (page["entries"].as_array().expect("one").len(), causes.len()),
        (1, 2)
    );
    let projects: BTreeSet<&str> = causes
        .iter()
        .filter_map(|one| one["projectId"].as_str())
        .collect();
    let both = [server.boats, server.tents].map(|project| project.uuid().to_string());
    assert_eq!(projects, both.iter().map(String::as_str).collect());

    for (left, cause) in causes.iter().enumerate() {
        let id = cause["id"].as_str().expect("an id");
        let lift = of(server.boats, &format!("/{id}/lift"));
        let short = server
            .ask(&owner(), Method::POST, &lift, json!({ "why": "Yes" }))
            .await;
        assert_eq!(short.0, StatusCode::BAD_REQUEST);
        assert_eq!(
            short.1["message"],
            "Say why this person may be written to again."
        );
        for _ in 0..2 {
            let lifted = server
                .post_as(&owner(), &lift, json!({ "why": REASONED }))
                .await;
            assert_eq!(lifted["stillHolds"], left == 0);
            let how = &lifted["entry"]["causes"][0]["lifted"];
            assert_eq!(
                (&how["how"], &how["why"]),
                (&json!("owner"), &json!(REASONED))
            );
            assert_eq!(how["by"], json!({ "kind": "person", "name": "Person 1" }));
        }
        let body = json!({ "addresses": ["ines@example.com"] });
        let answer = server.post(&of(server.boats, "/check"), body).await;
        assert_eq!(answer["answers"][0]["letters"], left == 1);
    }
    let audit = server.desk.bench.host.audit();
    assert_eq!(audit.len(), 2, "once for each, also when it is sent twice");
    let told = format!("{audit:?}");
    assert!(!told.contains("ines") && !told.contains(REASONED), "{told}");
    let page = server.search(server.boats, json!({ "lifted": true })).await;
    assert_eq!(
        addresses(&page),
        ["ines@example.com"],
        "it stays in the history"
    );
    let now = server.search(server.boats, json!({})).await;
    assert_eq!(addresses(&now).len(), 0);
}

#[tokio::test]
async fn what_an_owner_may_not_lift_stays() {
    let server = Server::new().await;
    for (address, reason, code) in [
        (
            "never@example.com",
            EntryReason::UnsubscribeAll,
            "person_lifts",
        ),
        ("legal@example.com", EntryReason::Legal, "never_lifted"),
    ] {
        server.noted(server.boats, address, reason).await;
        let id = server.cause_of(server.boats, address).await;
        let lift = of(server.boats, &format!("/{id}/lift"));
        let body = json!({ "why": REASONED });
        let (status, answer) = server.ask(&owner(), Method::POST, &lift, body).await;
        assert_eq!(
            (status, &answer["code"]),
            (StatusCode::CONFLICT, &json!(code))
        );
    }
    let nobody = of(server.boats, &format!("/{}/lift", Uuid::from_u128(9)));
    let body = json!({ "why": REASONED });
    let (status, _) = server.ask(&owner(), Method::POST, &nobody, body).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
