// SPDX-License-Identifier: Apache-2.0
//! The list of a project: its numbers, its search, its order and its pages.

use ever_pinler_core::actor::Actor;
use ever_pinler_people_api::{ContactId, Contacts, MergeContacts};
use ever_pinler_test_utils::{Transactions as _, call_in};

use super::*;

/// The names of a page in their order.
fn names(page: &Value) -> Vec<&str> {
    let people = page["people"].as_array().expect("a list").iter();
    people
        .map(|one| one["name"].as_str().unwrap_or("nobody"))
        .collect()
}

/// Five people, a day apart: Ada, Bo without a company, Cem without an address, Dora, and one without a name.
async fn five(server: &Server) {
    let person = |address: &str, name: &str, company: Value| {
        json!({
            "address": address,
            "firstName": name,
            "company": company,
            "source": { "basis": "customer" },
        })
    };
    let cem = json!({
        "login": {
            "host": "code.example.com",
            "name": "cem-codes",
            "link": "https://code.example.com/cem-codes",
        },
        "firstName": "Cem",
        "company": "birch",
        "source": { "basis": "none" },
    });
    for one in [
        person("ada@example.com", "Ada", json!("Cedar")),
        person("bo@example.org", "Bo", Value::Null),
        cem,
        person("dora_50%@example.com", "Dora", json!("Aspen")),
        a_customer("nobody@example.net"),
    ] {
        server.add(BOATS, one).await;
        server.later(Duration::DAY);
    }
}

async fn find(server: &Server, asked: Value) -> Value {
    let (status, page) = server.post(&of(BOATS, "/search"), asked).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

#[tokio::test]
async fn the_first_page_counts_everybody_and_the_latest_comes_first() {
    let server = server().await;
    five(&server).await;
    server.add(TOOLS, a_customer("eve@example.com")).await;
    let page = find(&server, json!({})).await;
    assert_eq!(names(&page), ["nobody", "Dora", "Cem", "Bo", "Ada"]);
    assert_eq!(page["numbers"], json!({ "people": 5, "withAddress": 4 }));
    assert_eq!(page["next"], Value::Null);
    let numbers = server.get(&of(BOATS, "/numbers")).await;
    assert_eq!(numbers, page["numbers"]);
}

#[tokio::test]
async fn a_word_is_found_in_the_name_the_address_the_company_and_the_login() {
    let server = server().await;
    five(&server).await;
    for (search, expected) in [
        ("ADA", vec!["Ada"]),
        ("example.org", vec!["Bo"]),
        ("birch", vec!["Cem"]),
        ("cem-codes", vec!["Cem"]),
        ("  ", vec!["nobody", "Dora", "Cem", "Bo", "Ada"]),
        // Each word has to be there, in any order.
        ("cedar ada", vec!["Ada"]),
        ("cedar dora", vec![]),
        // The signs of a pattern are letters like all others.
        ("50%", vec!["Dora"]),
        ("a_a", vec![]),
    ] {
        let page = find(&server, json!({ "search": search })).await;
        assert_eq!(names(&page), expected, "{search:?}");
        assert_eq!(page["numbers"]["people"], json!(expected.len()));
    }
}

/// Somebody is found by everything their page shows: the login of whoever was merged into them, and an earlier address.
#[tokio::test]
async fn a_login_that_was_merged_and_an_earlier_address_are_found() {
    let server = server().await;
    five(&server).await;
    let cem = find(&server, json!({ "search": "cem-codes" })).await;
    let ada = find(&server, json!({ "search": "ada" })).await;
    let id = |page: &Value| {
        let id = page["people"][0]["id"].as_str().expect("an id");
        ContactId(id.parse().expect("an id"))
    };
    let merge = MergeContacts {
        project: ProjectId::from(BOATS),
        stays: id(&ada),
        goes: id(&cem),
        actor: Actor::LocalOwner,
    };
    let [acme, _] = two_workspaces();
    let db = server.host.context(&PeopleModule).db().clone();
    let txn = db.begin(acme.id).await;
    let people = server.host.service::<dyn Contacts>(&PeopleModule);
    let merged = people.merge(&call_in(&acme), &txn, merge).await;
    merged.expect("an answer").expect("one person");
    db.keep(txn).await;
    let body = json!({ "address": "ada@boats.example", "source": { "basis": "customer" } });
    let path = of(BOATS, &format!("/{}", id(&ada).uuid()));
    let (status, moved) = server
        .ask(&editor(), Method::PATCH, &path, Some(body))
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["person"]["logins"][0]["name"], json!("cem-codes"));
    assert_eq!(moved["earlierAddresses"], json!(["ada@example.com"]));
    for search in ["cem-codes", "ada@example.com", "ada@boats.example"] {
        let page = find(&server, json!({ "search": search })).await;
        assert_eq!(names(&page), ["Ada"], "{search}");
        assert_eq!(page["numbers"]["people"], json!(1), "{search}");
    }
}

/// Every order, both ways, in pages of two: everybody once, and whoever has nothing there at the end.
#[tokio::test]
async fn pages_of_every_order_show_everybody_once() {
    let server = server().await;
    five(&server).await;
    let by_day = ["Ada", "Bo", "Cem", "Dora", "nobody"];
    let of_nothing = |mut names: Vec<&'static str>, with: usize| {
        names[with..].sort_unstable();
        names
    };
    for (sort, down, with, expected) in [
        ("added", false, 5, by_day),
        ("added", true, 5, ["nobody", "Dora", "Cem", "Bo", "Ada"]),
        ("changed", false, 5, by_day),
        ("name", false, 4, by_day),
        ("name", true, 4, ["Dora", "Cem", "Bo", "Ada", "nobody"]),
        ("company", false, 3, ["Dora", "Cem", "Ada", "Bo", "nobody"]),
        ("company", true, 3, ["Ada", "Cem", "Dora", "Bo", "nobody"]),
        ("last-heard", true, 0, by_day),
    ] {
        let mut asked = json!({ "sort": sort, "descending": down, "limit": 2 });
        let mut shown: Vec<String> = Vec::new();
        for page in 0..3 {
            let found = find(&server, asked.clone()).await;
            assert_eq!(found["numbers"].is_null(), page > 0, "counted once");
            shown.extend(names(&found).into_iter().map(str::to_owned));
            assert_eq!(found["next"].is_null(), page == 2, "{sort} at page {page}");
            asked["after"] = found["next"].clone();
        }
        shown[with..].sort_unstable();
        assert_eq!(shown, of_nothing(expected.to_vec(), with), "{sort} {down}");
    }
}

/// The place of a page can hold a name, so it is refused without being repeated.
#[tokio::test]
async fn a_place_that_is_none_is_refused_and_not_repeated() {
    let server = server().await;
    let asked = json!({ "search": "ines marti", "after": "ines marti" });
    let (status, refused) = server.post(&of(BOATS, "/search"), asked).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["code"], json!("invalid_cursor"));
    assert!(!refused.to_string().contains("ines"), "{refused}");
    for limit in [0, 201] {
        let asked = json!({ "limit": limit });
        let (status, _) = server.post(&of(BOATS, "/search"), asked).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}

/// Proxies and logs keep the address of a request. So no name, mail address or search word belongs there: a search is a
/// question with a body. Whoever adds a parameter here has to know that nobody types it about somebody.
#[tokio::test]
async fn no_operation_takes_words_in_its_address() {
    let (_, document, _) = PeopleModule.router().into_parts();
    let document = serde_json::to_value(&document).expect("a document");
    let paths = document["paths"].as_object().expect("paths");
    let operations = paths.values().filter_map(Value::as_object).flatten();
    let mut names: Vec<&str> = Vec::new();
    for (_, operation) in operations {
        let parameters = operation["parameters"].as_array();
        let every = parameters.into_iter().flatten();
        names.extend(every.filter_map(|one| one["name"].as_str()));
    }
    names.sort_unstable();
    names.dedup();
    let expected = [
        "after",
        "companyId",
        "field",
        "id",
        "limit",
        "mergeId",
        "noteId",
        "of",
        "offset",
        "pairId",
        "personId",
        "sourceId",
        "tagId",
    ];
    assert_eq!(names, expected);
}
