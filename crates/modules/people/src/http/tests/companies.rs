// SPDX-License-Identifier: Apache-2.0
//! The companies of a project: added, changed, listed, with what is known about each and who works there.

use super::*;

impl Server {
    async fn write(&self, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
        self.ask(&editor(), method, path, Some(body)).await
    }

    async fn find_companies(&self, asked: Value) -> Value {
        let (status, page) = self.post(&of_companies(BOATS, "/search"), asked).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page
    }
}

/// The name of each company of a page, or its site.
fn names(page: &Value) -> Vec<&str> {
    let companies = page["companies"].as_array().expect("a list").iter();
    let names = companies.map(|one| one["name"].as_str().or_else(|| one["site"].as_str()));
    names.map(|name| name.expect("a name")).collect()
}

/// The fields with a value, each with the value.
fn values(facts: &Value) -> Value {
    let facts = facts.as_array().expect("a list").iter();
    let filled = facts.filter(|fact| !fact["value"].is_null());
    filled
        .map(|fact| json!([fact["name"], fact["value"]]))
        .collect()
}

#[tokio::test]
async fn a_company_is_added_once_and_says_where_it_is_from() {
    let server = server().await;
    let birch = server
        .add_company(
            BOATS,
            json!({
                "name": " Birch Boats ",
                "site": "https://www.birch.example.com/about",
                "place": "https://fair.example.org/exhibitors",
            }),
        )
        .await;
    assert_eq!(birch["newHere"], json!(true));
    let expected = json!({
        "id": company_of(&birch),
        "name": "Birch Boats",
        "site": "birch.example.com",
        "country": null,
        "size": null,
        "technologies": [],
        "belongsTo": null,
        "tags": [],
        "people": 0,
        "lastHeardAt": null,
        "lastWrittenAt": null,
        "addedAt": "2026-03-02T09:00:00.000Z",
        "changedAt": "2026-03-02T09:00:00.000Z",
        "example": false,
    });
    assert_eq!(birch["company"], expected);
    let source = json!([{
        "id": birch["sources"][0]["id"],
        "kind": "page",
        "place": "https://fair.example.org/exhibitors",
        "link": "https://fair.example.org/exhibitors",
        "site": "fair.example.org",
        "at": "2026-03-02T09:00:00.000Z",
    }]);
    assert_eq!(birch["sources"], source);
    assert_eq!(values(&birch["facts"]), json!([]));
    let fields = birch["facts"].as_array().expect("a list");
    assert_eq!(fields.len(), 3, "the empty fields are there too");

    server.later(Duration::HOUR);
    let again = json!({ "site": "birch.example.com", "name": "Birch" });
    let again = server.add_company(BOATS, again).await;
    assert_eq!(again["newHere"], json!(false));
    assert_eq!(again["company"], expected);
    let read = server
        .get(&of_companies(BOATS, &format!("/{}", company_of(&birch))))
        .await;
    assert_eq!(read["sources"].as_array().expect("a list").len(), 2);

    for (company, path, sentence) in [
        (json!({}), "name", "Give a name or a site."),
        (
            json!({ "site": "birch" }),
            "site",
            "must be a public site, such as example.com",
        ),
    ] {
        let (status, refused) = server.post(&of_companies(BOATS, ""), company).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(wrong(&refused), [(path, sentence)]);
    }
}

#[tokio::test]
async fn the_details_of_a_company_change_and_null_clears_one() {
    let server = server().await;
    let birch = json!({ "site": "birch.example.com" });
    let birch = server.add_company(BOATS, birch).await;
    let path = of_companies(BOATS, &format!("/{}", company_of(&birch)));
    server.later(Duration::HOUR);
    let details = json!({ "name": "Birch Boats", "country": "DE", "size": "11 - 50" });
    let (status, changed) = server.write(Method::PATCH, &path, details).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let company = &changed["company"];
    assert_eq!(company["name"], json!("Birch Boats"));
    assert_eq!(company["site"], json!("birch.example.com"));
    assert_eq!(company["country"], json!("DE"));
    assert_eq!(company["size"], json!("11-50"));
    assert_eq!(company["changedAt"], json!("2026-03-02T10:00:00.000Z"));
    let seen = &changed["facts"][0]["seen"];
    assert_eq!(seen["kind"], json!("typed"));
    assert_eq!(seen["by"]["name"], json!("Person 1"));

    server.later(Duration::HOUR);
    let details = json!({ "size": null, "site": null });
    let (status, changed) = server.write(Method::PATCH, &path, details).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["company"]["size"], Value::Null);
    assert_eq!(changed["company"]["site"], Value::Null);
    let earlier = json!([["people.company-size", "11-50"]]);
    assert_eq!(values(&changed["earlier"]), earlier);

    for (details, path_of_it, sentence) in [
        (
            json!({ "size": "many" }),
            "size",
            "must be a number of people, such as 40, 11-50 or 1000+",
        ),
        (
            json!({ "name": "Birch", "country": "de" }),
            "country",
            "must be a country as two capital letters, such as DE",
        ),
        (json!({ "name": null }), "name", "Give a name or a site."),
    ] {
        let (status, refused) = server.write(Method::PATCH, &path, details).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(wrong(&refused), [(path_of_it, sentence)]);
    }
    let after = server.get(&path).await;
    assert_eq!(after, changed, "a refusal changes nothing");
}

#[tokio::test]
async fn one_site_is_one_company() {
    let server = server().await;
    let birch = json!({ "name": "Birch Boats", "site": "birch.example.com" });
    let birch = server.add_company(BOATS, birch).await;
    let cedar = json!({ "name": "Cedar Tools" });
    let cedar = server.add_company(BOATS, cedar).await;
    let path = of_companies(BOATS, &format!("/{}", company_of(&cedar)));
    let taken = json!({ "site": "birch.example.com" });
    let (status, refused) = server.write(Method::PATCH, &path, taken).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], json!("site_taken"));
    assert_eq!(refused["company"], birch["company"]["id"]);
    let sentence = "Birch Boats has this site here. Merge the two instead.";
    assert_eq!(refused["message"], json!(sentence));

    // Two of one name are two companies as long as each has a site.
    let named = json!({ "name": "Birch Boats" });
    let (status, _) = server.write(Method::PATCH, &path, named).await;
    assert_eq!(status, StatusCode::OK);
    let site = json!({ "site": "birch.example.org" });
    let (status, _) = server.write(Method::PATCH, &path, site).await;
    assert_eq!(status, StatusCode::OK);
    let without_site = json!({ "site": null });
    let (status, _) = server
        .write(Method::PATCH, &path, without_site.clone())
        .await;
    assert_eq!(status, StatusCode::OK);
    let first = of_companies(BOATS, &format!("/{}", company_of(&birch)));
    let (status, refused) = server.write(Method::PATCH, &first, without_site).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], json!("name_taken"));
}

#[tokio::test]
async fn a_company_uses_many_things_and_each_only_once() {
    let server = server().await;
    let birch = json!({ "name": "Birch Boats" });
    let birch = server.add_company(BOATS, birch).await;
    let path = of_companies(BOATS, &format!("/{}/facts", company_of(&birch)));
    let uses = json!({
        "facts": [{ "name": "people.company-country", "value": "PT" }],
        "technologies": { "add": ["PostgreSQL", "axum", "postgresql"] },
    });
    let (status, known) = server.write(Method::PUT, &path, uses).await;
    assert_eq!(status, StatusCode::OK, "{known}");
    assert_eq!(known["company"]["country"], json!("PT"));
    let technologies = json!(["axum", "PostgreSQL"]);
    assert_eq!(known["company"]["technologies"], technologies);
    assert_eq!(
        values(&known["facts"]),
        json!([
            ["people.company-country", "PT"],
            ["people.company-technology", "axum"],
            ["people.company-technology", "PostgreSQL"],
        ])
    );

    server.later(Duration::HOUR);
    let uses = json!({ "technologies": { "add": ["AXUM", "Valkey"], "takeOff": ["postgresql", "MySQL"] } });
    let (status, known) = server.write(Method::PUT, &path, uses).await;
    assert_eq!(status, StatusCode::OK, "{known}");
    let technologies = json!(["axum", "Valkey"]);
    assert_eq!(known["company"]["technologies"], technologies);
    let earlier = json!([["people.company-technology", "PostgreSQL"]]);
    assert_eq!(values(&known["earlier"]), earlier);

    for (facts, place) in [
        (
            json!({ "facts": [{ "name": "people.role", "value": "Buyer" }] }),
            "facts.0.name",
        ),
        (
            json!({ "facts": [{ "name": "people.company-size", "value": "-1" }] }),
            "facts.0.value",
        ),
        (
            json!({ "technologies": { "add": ["Valkey 9", " "] } }),
            "technologies.add.1",
        ),
        (
            json!({ "facts": [
                { "name": "people.company-country", "value": "PT" },
                { "name": "people.company-country", "value": "DE" },
            ] }),
            "facts.1.name",
        ),
    ] {
        let (status, refused) = server.write(Method::PUT, &path, facts).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(wrong(&refused)[0].0, place);
    }
    let many: Vec<String> = (0..51).map(|one| format!("tool {one}")).collect();
    let many = json!({ "technologies": { "add": many } });
    let (status, _) = server.write(Method::PUT, &path, many).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// A search reads like the one of people: a page at a time, and the first one counts.
#[tokio::test]
async fn the_companies_are_a_list_with_who_works_there() {
    let server = server().await;
    for company in [
        json!({ "name": "Cedar Tools" }),
        json!({ "site": "aspen.example.com" }),
        json!({ "name": "Birch Boats", "site": "birch.example.com" }),
    ] {
        server.add_company(BOATS, company).await;
        server.later(Duration::DAY);
    }
    server
        .add_company(TOOLS, json!({ "name": "Dogwood" }))
        .await;
    let mut ines = a_customer("ines@birch.example.com");
    ines["firstName"] = json!("Ines");
    server.add(BOATS, ines).await;
    server.add(BOATS, a_customer("mia@birch.example.com")).await;
    server.add(BOATS, a_customer("tom@example.net")).await;

    let page = server.find_companies(json!({ "search": "e" })).await;
    let expected = [
        "example.net",
        "Birch Boats",
        "aspen.example.com",
        "Cedar Tools",
    ];
    assert_eq!(names(&page), expected);
    assert_eq!(page["count"], json!(4));
    assert_eq!(page["next"], Value::Null);
    let birch = &page["companies"][1];
    assert_eq!(birch["people"], json!(2));

    let staff = json!({ "company": birch["id"], "sort": "name" });
    let (_, staff) = server.post(&of(BOATS, "/search"), staff).await;
    assert_eq!(staff["numbers"]["people"], json!(2));
    let first = &staff["people"][0];
    assert_eq!(first["name"], json!("Ines"));
    let workplace = json!({
        "id": birch["id"],
        "name": "Birch Boats",
        "site": "birch.example.com",
    });
    assert_eq!(first["workplace"], workplace);

    let page = server
        .find_companies(json!({ "sort": "name", "limit": 3 }))
        .await;
    let expected = ["aspen.example.com", "Birch Boats", "Cedar Tools"];
    assert_eq!(names(&page), expected);
    let next = json!({ "sort": "name", "limit": 3, "after": page["next"] });
    let page = server.find_companies(next).await;
    assert_eq!(names(&page), ["example.net"]);
    assert_eq!(page["count"], Value::Null);
    for (search, expected) in [
        ("BIRCH", vec!["Birch Boats"]),
        ("tools cedar", vec!["Cedar Tools"]),
        ("dogwood", vec![]),
    ] {
        let page = server.find_companies(json!({ "search": search })).await;
        assert_eq!(names(&page), expected, "{search}");
        assert_eq!(page["count"], json!(expected.len()));
    }
    let asked = json!({ "after": "nowhere" });
    let (status, refused) = server.post(&of_companies(BOATS, "/search"), asked).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["code"], json!("invalid_cursor"));
}

/// The id of a company of another project answers like one that never was.
#[tokio::test]
async fn no_project_reads_the_companies_of_another() {
    let server = server().await;
    let birch = json!({ "name": "Birch Boats", "site": "birch.example.com" });
    let birch = server.add_company(TOOLS, birch).await;
    let nobody = Uuid::from_u128(1).to_string();
    for id in [company_of(&birch), nobody.as_str()] {
        let path = of_companies(BOATS, &format!("/{id}"));
        let tags = format!("{path}/tags");
        let facts = format!("{path}/facts");
        let uses = json!({ "technologies": { "add": ["Valkey"] } });
        for (method, path, body) in [
            (Method::GET, &path, None),
            (Method::PATCH, &path, Some(json!({ "country": "DE" }))),
            (Method::PUT, &tags, Some(json!({ "tags": ["Press"] }))),
            (Method::PUT, &facts, Some(uses)),
        ] {
            let (status, refused) = server.ask(&editor(), method, path, body).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            assert_eq!(refused["message"], json!("Company was not found."));
        }
    }
    let here = json!({ "site": "birch.example.com" });
    let here = server.add_company(BOATS, here).await;
    assert_eq!(here["newHere"], json!(true));
    assert_eq!(here["company"]["name"], Value::Null);
}
