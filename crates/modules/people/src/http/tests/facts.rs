// SPDX-License-Identifier: Apache-2.0
//! What is known about a person, value by value.

use super::*;

impl Server {
    async fn save(&self, person: &str, facts: Value) -> (StatusCode, Value) {
        let path = of(BOATS, &format!("/{person}/facts"));
        let body = Some(json!({ "facts": facts }));
        self.ask(&editor(), Method::PUT, &path, body).await
    }
}

/// The names of the fields with a value, each with the value.
fn values(facts: &Value) -> Value {
    let facts = facts.as_array().expect("a list").iter();
    let filled = facts.filter(|fact| !fact["value"].is_null());
    filled
        .map(|fact| json!([fact["name"], fact["value"]]))
        .collect()
}

fn named<'a>(facts: &'a Value, name: &str) -> &'a Value {
    let mut facts = facts.as_array().expect("a list").iter();
    facts.find(|fact| fact["name"] == json!(name)).expect(name)
}

#[tokio::test]
async fn every_value_says_where_it_is_from() {
    let server = server().await;
    let ines = server
        .add(
            BOATS,
            json!({
                "address": "ines@example.com",
                "firstName": "Ines",
                "ownFields": { "plan": "Team" },
                "source": { "basis": "business-contact", "place": "https://example.com/team" },
            }),
        )
        .await;
    let ines = id_of(&ines);
    server.later(Duration::HOUR);
    let facts = json!([
        { "name": "people.role", "value": " Buyer " },
        { "name": "people.own-plan", "value": "Solo" },
        { "name": "people.outcome", "value": "won" },
    ]);
    let (status, known) = server.save(ines, facts).await;
    assert_eq!(status, StatusCode::OK, "{known}");
    let read = server.get(&of(BOATS, &format!("/{ines}/facts"))).await;
    assert_eq!(read, known);
    assert_eq!(
        values(&known["facts"]),
        json!([
            ["people.first-name", "Ines"],
            ["people.role", "Buyer"],
            ["people.outcome", "won"],
            ["people.own-plan", "Solo"],
        ])
    );
    let first_name = json!({
        "name": "people.first-name",
        "label": "first name",
        "part": "people",
        "kind": "text",
        "choices": [],
        "about": null,
        "value": "Ines",
        "seen": {
            "kind": "page",
            "place": "https://example.com/team",
            "site": "example.com",
            "at": "2026-03-02T09:00:00.000Z",
            "by": { "kind": "person", "name": named(&known["facts"], "people.role")["seen"]["by"]["name"] },
        },
        "endsAt": null,
    });
    assert_eq!(named(&known["facts"], "people.first-name"), &first_name);
    let role = &named(&known["facts"], "people.role")["seen"];
    assert_eq!(role["kind"], json!("typed"));
    assert_eq!(role["at"], json!("2026-03-02T10:00:00.000Z"));
    assert!(role["by"]["name"].is_string());
    let empty = named(&known["facts"], "people.country");
    assert_eq!(empty["value"], Value::Null);
    assert_eq!(empty["seen"], Value::Null);
    assert_eq!(
        values(&known["earlier"]),
        json!([["people.own-plan", "Team"]])
    );
    let person = server.get(&of(BOATS, &format!("/{ines}"))).await;
    assert_eq!(person["person"]["ownFields"], json!({ "plan": "Solo" }));

    let nothing = json!([{ "name": "people.first-name", "value": null }]);
    let (_, known) = server.save(ines, nothing).await;
    assert_eq!(
        named(&known["facts"], "people.first-name")["value"],
        Value::Null
    );
    let person = server.get(&of(BOATS, &format!("/{ines}"))).await;
    assert_eq!(person["person"]["name"], Value::Null);
}

#[tokio::test]
async fn all_of_it_is_written_or_none() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let ines = id_of(&ines);
    let facts = json!([
        { "name": "people.role", "value": "Buyer" },
        { "name": "people.outcome", "value": "maybe" },
        { "name": "scoring.score", "value": "100" },
        { "name": "people.country", "value": "Germany" },
        { "name": "people.own-plan", "value": "Team" },
    ]);
    let (status, refused) = server.save(ines, facts).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        wrong(&refused),
        [
            ("facts.1.value", "must be one of its choices"),
            ("facts.2.name", "must be a field of the people here"),
            (
                "facts.3.value",
                "must be a country as two capital letters, such as DE"
            ),
            ("facts.4.name", "must be a field of the people here"),
        ]
    );
    let known = server.get(&of(BOATS, &format!("/{ines}/facts"))).await;
    assert_eq!(values(&known["facts"]), json!([]));
    let one = json!({ "name": "people.role", "value": "Buyer" });
    let (status, refused) = server.save(ines, json!(vec![one; 51])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(wrong(&refused), [("facts", "may hold at most 50")]);
}
