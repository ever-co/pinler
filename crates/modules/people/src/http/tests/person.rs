// SPDX-License-Identifier: Apache-2.0
//! One person: added, read, changed, and where they come from.

use super::*;

/// The whole answer for somebody, so that a member that goes or gets another form shows here.
#[tokio::test]
async fn a_person_is_added_and_read_back() {
    let server = server().await;
    let added = server
        .add(
            BOATS,
            json!({
                "address": " Ines@Example.com ",
                "firstName": "Ines",
                "lastName": "Marti",
                "company": "Example Boats",
                "country": "ES",
                "language": "es",
                "ownFields": { "plan": "Team" },
                "source": { "basis": "business-contact", "place": "https://example.com/team" },
            }),
        )
        .await;
    let id = id_of(&added).to_owned();
    let read = server.get(&of(BOATS, &format!("/{id}"))).await;
    assert_eq!(added["newHere"], json!(true));
    assert_eq!(added["person"], read["person"]);
    assert_eq!(added["sources"], read["sources"]);
    let expected = json!({
        "person": {
            "id": id,
            "address": "ines@example.com",
            "addressState": "not-checked",
            "name": "Ines Marti",
            "firstName": "Ines",
            "lastName": "Marti",
            "company": "Example Boats",
            "workplace": {
                "id": read["person"]["workplace"]["id"],
                "name": "Example Boats",
                "site": "example.com",
            },
            "phone": null,
            "country": "ES",
            "language": "es",
            "timeZone": null,
            "ownFields": { "plan": "Team" },
            "logins": [],
            "tags": [],
            "basis": "business-contact",
            "sourceKind": "page",
            "lastHeardAt": null,
            "lastWrittenAt": null,
            "addedAt": "2026-03-02T09:00:00.000Z",
            "changedAt": "2026-03-02T09:00:00.000Z",
            "example": false,
        },
        "note": null,
        "earlierAddresses": [],
        "sources": [{
            "id": read["sources"][0]["id"],
            "kind": "page",
            "basis": "business-contact",
            "place": "https://example.com/team",
            "link": "https://example.com/team",
            "site": "example.com",
            "allowsMail": "unknown",
            "gaveAddress": true,
            "at": "2026-03-02T09:00:00.000Z",
            "toldAt": null,
            "struckAt": null,
            "struckWhy": null,
        }],
        "positions": {
            "present": {
                "company": read["person"]["workplace"],
                "role": null,
                "from": null,
                "to": null,
            },
            "earlier": [],
        },
        "relations": { "looksAfter": [], "introducedBy": [], "introduced": [], "introducedCount": 0 },
        "tellBy": "2026-04-01",
    });
    assert_eq!(read, expected);
}

#[tokio::test]
async fn somebody_who_is_here_already_only_gets_what_was_empty() {
    let server = server().await;
    let mut person = a_customer("ines@example.com");
    person["firstName"] = json!("Ines");
    let first = server.add(BOATS, person.clone()).await;
    server.later(Duration::DAY);
    person["firstName"] = json!("Agnes");
    person["company"] = json!("Example Boats");
    let again = server.add(BOATS, person).await;
    assert_eq!(again["newHere"], json!(false));
    assert_eq!(id_of(&again), id_of(&first));
    assert_eq!(again["person"]["firstName"], json!("Ines"));
    assert_eq!(again["person"]["company"], json!("Example Boats"));
    let added_at = &again["person"]["addedAt"];
    assert_eq!(added_at, "2026-03-02T09:00:00.000Z");
}

/// An answer that got lost makes nobody and nothing twice.
#[tokio::test]
async fn the_same_request_twice_leaves_one_person_with_one_source() {
    let server = server().await;
    let first = server.add(BOATS, a_customer("ines@example.com")).await;
    server.later(Duration::seconds(20));
    let again = server.add(BOATS, a_customer("ines@example.com")).await;
    assert_eq!(first["person"], again["person"]);
    assert_eq!(again["sources"].as_array().map(Vec::len), Some(1));
    server.later(Duration::HOUR);
    let later = server.add(BOATS, a_customer("ines@example.com")).await;
    assert_eq!(later["sources"].as_array().map(Vec::len), Some(2));
}

#[tokio::test]
async fn what_is_missing_or_not_kept_is_said_and_nobody_is_added() {
    let server = server().await;
    let login = json!({
        "host": "code.example.com",
        "name": "ines",
        "link": "https://code.example.com/ines",
    });
    let customer = json!({ "basis": "customer" });
    let long = "x".repeat(201);
    let cases = [
        (
            json!({ "source": customer }),
            ("address", "Give an address, or a login with its link."),
        ),
        (
            json!({ "address": "ines@example.com" }),
            ("source", "Say how you know this person."),
        ),
        (
            json!({ "address": "ines@example.com", "login": login, "source": customer }),
            ("login", "Give an address or a login, not both."),
        ),
        (
            json!({ "address": "ines@example.com", "source": { "basis": "business-contact" } }),
            (
                "source.place",
                "Say where you know this person from, or give the page you read the address on.",
            ),
        ),
        (
            json!({ "address": "ines", "source": customer }),
            ("address", "must be an e-mail address"),
        ),
        (
            json!({ "address": "ines@example.com", "country": "Spain", "source": customer }),
            (
                "country",
                "must be a country as two capital letters, such as DE",
            ),
        ),
        (
            json!({
                "login": { "host": "code.example.com", "name": "ines", "link": "https://example.org/ines" },
                "source": customer,
            }),
            (
                "login.link",
                "must be the https address of their page there",
            ),
        ),
        (
            json!({ "address": "ines@example.com", "firstName": long, "source": customer }),
            (
                "firstName",
                "firstName must be shorter than or equal to 200 characters",
            ),
        ),
    ];
    for (person, expected) in cases {
        let (status, refused) = server.post(&of(BOATS, ""), person.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{person}");
        assert_eq!(refused["code"], json!("validation_failed"));
        assert_eq!(wrong(&refused), [expected], "{person}");
    }

    let from_code = json!({
        "address": "ines@example.com",
        "source": { "basis": "business-contact", "place": "https://github.com/ines" },
    });
    let (status, refused) = server.post(&of(BOATS, ""), from_code).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], json!("address_not_kept"));
    let numbers = server.get(&of(BOATS, "/numbers")).await;
    assert_eq!(numbers, json!({ "people": 0, "withAddress": 0 }));
    assert_eq!(server.host.events(), []);
}

#[tokio::test]
async fn what_is_left_out_stays_and_null_clears_it() {
    let server = server().await;
    let mut person = a_customer("ines@example.com");
    person["firstName"] = json!("Ines");
    person["phone"] = json!("+34 600 000 000");
    person["ownFields"] = json!({ "plan": "Team", "seats": "12" });
    let added = server.add(BOATS, person).await;
    let path = of(BOATS, &format!("/{}", id_of(&added)));
    let body = json!({ "phone": null, "company": "Example Boats", "ownFields": { "plan": null } });
    let (status, changed) = server
        .ask(&editor(), Method::PATCH, &path, Some(body))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let person = &changed["person"];
    assert_eq!(person["firstName"], json!("Ines"));
    assert_eq!(person["phone"], Value::Null);
    assert_eq!(person["company"], json!("Example Boats"));
    assert_eq!(person["ownFields"], json!({ "seats": "12" }));
}

#[tokio::test]
async fn a_new_address_keeps_the_person_and_shows_the_earlier_one() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let path = of(BOATS, &format!("/{}", id_of(&ines)));
    let moved = json!({ "address": "ines@boats.example" });
    let change = |body: Value| {
        let (server, path) = (&server, &path);
        async move { server.ask(&editor(), Method::PATCH, path, Some(body)).await }
    };
    let (status, refused) = change(moved.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        wrong(&refused),
        [("source", "Say how you know this person.")]
    );
    let mut moved = moved;
    moved["source"] = json!({ "basis": "customer", "place": "She told us" });
    let (status, changed) = change(moved).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(id_of(&changed), id_of(&ines));
    assert_eq!(changed["person"]["address"], json!("ines@boats.example"));
    assert_eq!(changed["earlierAddresses"], json!(["ines@example.com"]));

    // Whoever adds the earlier address finds her.
    let again = server.add(BOATS, a_customer("ines@example.com")).await;
    assert_eq!(id_of(&again), id_of(&ines));
    assert_eq!(again["newHere"], json!(false));
}

#[tokio::test]
async fn an_address_of_somebody_else_here_is_refused_with_their_name() {
    let server = server().await;
    let mut person = a_customer("ines@example.com");
    person["firstName"] = json!("Ines");
    person["lastName"] = json!("Marti");
    let ines = server.add(BOATS, person).await;
    let mia = server.add(BOATS, a_customer("mia@example.com")).await;
    let elsewhere = server.add(TOOLS, a_customer("ada@example.com")).await;
    let path = of(BOATS, &format!("/{}", id_of(&mia)));
    let take = |address: &str| {
        let source = json!({ "basis": "customer" });
        let body = json!({ "address": address, "source": source });
        let (server, path) = (&server, &path);
        async move { server.ask(&editor(), Method::PATCH, path, Some(body)).await }
    };
    let (status, refused) = take("ines@example.com").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], json!("address_taken"));
    let sentence = "Ines Marti has this address here. Merge the two instead.";
    assert_eq!(refused["message"], json!(sentence));
    assert_eq!(refused["contact"], json!(id_of(&ines)));
    // That another project knows somebody with it is no reason, and nobody hears it.
    let (status, changed) = take("ada@example.com").await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(id_of(&changed), id_of(&mia));
    let path = of(TOOLS, &format!("/{}", id_of(&elsewhere)));
    let ada = server.get(&path).await;
    assert_eq!(ada["person"]["address"], json!("ada@example.com"));
}

#[tokio::test]
async fn a_source_that_was_wrong_stays_readable_and_counts_no_more() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let id = id_of(&ines).to_owned();
    server.later(Duration::HOUR);
    let more = json!({ "source": { "basis": "asked-us", "place": "Our stand in Sitges" } });
    let path = of(BOATS, &format!("/{id}/sources"));
    let (status, noted) = server.post(&path, more).await;
    assert_eq!(status, StatusCode::OK, "{noted}");
    assert_eq!(noted["sources"][1]["gaveAddress"], json!(true));
    assert_eq!(noted["person"]["basis"], json!("customer"));

    let first = noted["sources"][0]["id"].as_str().expect("an id");
    let strike = of(BOATS, &format!("/sources/{first}/strike"));
    let (status, refused) = server.post(&strike, json!({ "why": " " })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        wrong(&refused),
        [("why", "must say in some words what is wrong")]
    );
    let why = json!({ "why": "She only asked for a price" });
    let (status, struck) = server.post(&strike, why).await;
    assert_eq!(status, StatusCode::OK, "{struck}");
    assert_eq!(struck["person"]["basis"], json!("asked-us"));
    let last = &struck["sources"][1];
    assert_eq!(last["id"], json!(first));
    assert_eq!(last["struckWhy"], json!("She only asked for a price"));
    assert_eq!(last["struckAt"], json!("2026-03-02T10:00:00.000Z"));
    // The first reason stays.
    let (status, again) = server.post(&strike, json!({ "why": "No" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["sources"], struck["sources"]);
}

/// An address read at such a host is not kept, and neither is a claim that this one is from there.
#[tokio::test]
async fn a_source_of_a_host_of_code_gives_nobody_an_address() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let path = of(BOATS, &format!("/{}/sources", id_of(&ines)));
    let source = json!({ "basis": "business-contact", "place": "https://github.com/ines" });
    let (status, refused) = server.post(&path, json!({ "source": source })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], json!("address_not_kept"));
    let only_the_page = json!({ "source": source, "gaveAddress": false });
    let (status, noted) = server.post(&path, only_the_page).await;
    assert_eq!(status, StatusCode::OK, "{noted}");
    assert_eq!(noted["sources"][1]["gaveAddress"], json!(false));
}

/// Strikes a source of the first project.
async fn strike(server: &Server, source: &Value) -> Value {
    let id = source["id"].as_str().expect("an id");
    let path = of(BOATS, &format!("/sources/{id}/strike"));
    let (status, struck) = server.post(&path, json!({ "why": "Wrong" })).await;
    assert_eq!(status, StatusCode::OK, "{struck}");
    struck
}

fn from_a_page(number: u32) -> Value {
    let place = format!("https://example.com/team/{number}");
    json!({ "basis": "business-contact", "place": place })
}

/// Nobody gets out of telling her by calling the page wrong, and one more page does not put it off.
#[tokio::test]
async fn the_day_to_tell_somebody_stays_when_its_source_was_wrong() {
    let server = server().await;
    let read = json!({ "address": "ines@example.com", "source": from_a_page(1) });
    let ines = server.add(BOATS, read).await;
    assert_eq!(ines["tellBy"], json!("2026-04-01"));
    server.later(Duration::days(10));
    let struck = strike(&server, &ines["sources"][0]).await;
    assert_eq!(struck["person"]["address"], json!("ines@example.com"));
    assert_eq!(struck["tellBy"], json!("2026-04-01"));
    let path = of(BOATS, &format!("/{}/sources", id_of(&ines)));
    let more = json!({ "source": from_a_page(2) });
    let (status, noted) = server.post(&path, more).await;
    assert_eq!(status, StatusCode::OK, "{noted}");
    assert_eq!(noted["tellBy"], json!("2026-04-01"));
    // She gave it herself after all.
    let more = json!({ "source": { "basis": "customer" } });
    let (_, noted) = server.post(&path, more).await;
    assert_eq!(noted["tellBy"], Value::Null);
}

#[tokio::test]
async fn somebody_who_did_not_give_the_address_themselves_is_told_too() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    assert_eq!(ines["tellBy"], Value::Null);
    let struck = strike(&server, &ines["sources"][0]).await;
    assert_eq!(struck["person"]["address"], json!("ines@example.com"));
    assert_eq!(struck["tellBy"], json!("2026-04-01"));
}

#[tokio::test]
async fn of_too_many_struck_sources_the_first_one_goes() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let path = of(BOATS, &format!("/{}/sources", id_of(&ines)));
    let mut struck = Value::Null;
    for number in 0..52 {
        server.later(Duration::HOUR);
        let more = json!({ "source": from_a_page(number), "gaveAddress": false });
        let (status, noted) = server.post(&path, more).await;
        assert_eq!(status, StatusCode::OK, "{noted}");
        let standing = noted["sources"].as_array().expect("sources").iter();
        let newest = standing.rev().find(|one| one["struckAt"].is_null());
        struck = strike(&server, newest.expect("the new one")).await;
    }
    let sources = struck["sources"].as_array().expect("sources");
    assert_eq!(sources.len(), 51, "the one that stands and 50 struck ones");
    let place = |at: usize| sources[at]["place"].as_str();
    assert_eq!(place(0), None);
    assert_eq!(place(1), Some("https://example.com/team/2"));
    assert_eq!(place(50), Some("https://example.com/team/51"));
}
