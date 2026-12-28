// SPDX-License-Identifier: Apache-2.0
//! Where somebody works and worked, what they look after, who introduced them, and which company belongs to which.

use super::*;

impl Server {
    async fn put(&self, id: &str, what: &str, body: Value) -> (StatusCode, Value) {
        let path = of(BOATS, &format!("/{id}/{what}"));
        self.ask(&editor(), Method::PUT, &path, Some(body)).await
    }

    async fn tell(&self, id: &str, what: &str, body: Value) -> Value {
        let (status, saved) = self.put(id, what, body).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        saved
    }

    async fn read(&self, id: &str) -> Value {
        self.get(&of(BOATS, &format!("/{id}"))).await
    }

    /// The addresses of everybody who works at a company.
    async fn staff_of(&self, company: &str) -> Vec<String> {
        let asked = json!({ "company": company });
        let (status, page) = self.post(&of(BOATS, "/search"), asked).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let people = page["people"].as_array().expect("a list").iter();
        let addresses = people.map(|one| one["address"].as_str().expect("an address"));
        addresses.map(str::to_owned).collect()
    }
}

#[tokio::test]
async fn a_person_has_one_present_position_and_earlier_ones() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let id = id_of(&ines);
    let birch = json!({ "name": "Birch Boats", "site": "birch.example.com" });
    let birch = server.add_company(BOATS, birch).await;
    server.later(Duration::HOUR);
    let cedar = |role: &str, from: Value, to: &str| json!({ "company": { "name": "Cedar Tools" }, "role": role, "from": from, "to": to });
    let input = json!({
        "present": {
            "company": { "id": company_of(&birch) },
            "role": " Head of sales ",
            "from": "2024-03-01",
        },
        "earlier": [
            cedar("Buyer", Value::Null, "2019-05-31"),
            cedar("Head of purchasing", json!("2019-06-01"), "2024-02-29"),
        ],
    });
    let saved = server.tell(id, "positions", input).await;
    let company = json!({
        "id": company_of(&birch), "name": "Birch Boats", "site": "birch.example.com",
    });
    let cedar = saved["positions"]["earlier"][0]["company"].clone();
    assert_eq!(cedar["name"], json!("Cedar Tools"));
    let expected = json!({
        "present": {
            "company": company, "role": "Head of sales", "from": "2024-03-01", "to": null,
        },
        "earlier": [
            {
                "company": cedar,
                "role": "Head of purchasing",
                "from": "2019-06-01",
                "to": "2024-02-29",
            },
            { "company": cedar, "role": "Buyer", "from": null, "to": "2019-05-31" },
        ],
    });
    assert_eq!(saved["positions"], expected);
    assert_eq!(server.read(id).await["positions"], expected);
    assert_eq!(saved["person"]["company"], json!("Birch Boats"));
    assert_eq!(saved["person"]["workplace"], company);
    let changed_at = &saved["person"]["changedAt"];
    assert_eq!(changed_at, "2026-03-02T10:00:00.000Z");

    // Only where somebody works now counts.
    let staff = server.staff_of(company_of(&birch)).await;
    assert_eq!(staff, ["ines@example.com"]);
    let cedar = cedar["id"].as_str().expect("an id");
    assert_eq!(server.staff_of(cedar).await.len(), 0);
    let facts = server.get(&of(BOATS, &format!("/{id}/facts"))).await;
    let mut facts = facts["facts"].as_array().expect("a list").iter();
    let role = facts.find(|fact| fact["name"] == json!("people.role"));
    assert_eq!(role.expect("a role")["value"], json!("Head of sales"));
}

#[tokio::test]
async fn the_present_position_stays_when_it_is_left_out_and_ends_with_null() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let id = id_of(&ines);
    let present = json!({ "company": { "name": "Birch Boats" }, "from": "2024-03-01" });
    let input = json!({ "present": present, "earlier": [] });
    let first = server.tell(id, "positions", input).await;
    server.later(Duration::HOUR);
    let input = json!({ "earlier": [{ "company": { "name": "Cedar Tools" } }] });
    let second = server.tell(id, "positions", input.clone()).await;
    let present = |saved: &Value| saved["positions"]["present"].clone();
    assert_eq!(present(&second), present(&first));
    assert_eq!(second["positions"]["earlier"][0]["role"], Value::Null);
    let changed_at = second["person"]["changedAt"].clone();

    // The same once more changes nothing.
    server.later(Duration::HOUR);
    let third = server.tell(id, "positions", input).await;
    assert_eq!(third["positions"], second["positions"]);
    assert_eq!(third["person"]["changedAt"], changed_at);

    // A role alone can have a first day too.
    let alone = json!({ "present": { "role": "Buyer", "from": "2024-03-01" }, "earlier": [] });
    let alone = server.tell(id, "positions", alone).await;
    let expected = json!({ "company": null, "role": "Buyer", "from": "2024-03-01", "to": null });
    assert_eq!(present(&alone), expected);

    let gone = json!({ "present": null, "earlier": [] });
    let gone = server.tell(id, "positions", gone).await;
    let nowhere = json!({ "present": null, "earlier": [] });
    assert_eq!(gone["positions"], nowhere);
    assert_eq!(gone["person"]["company"], Value::Null);
    assert_eq!(gone["person"]["workplace"], Value::Null);
}

/// Since when somebody works at a company is said of that company alone.
#[tokio::test]
async fn another_company_does_not_take_the_first_day_along() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let id = id_of(&ines);
    let present = json!({ "company": { "name": "Birch Boats" }, "from": "2024-03-01" });
    let input = json!({ "present": present, "earlier": [] });
    server.tell(id, "positions", input).await;
    let path = of(BOATS, &format!("/{id}"));
    let body = Some(json!({ "company": "Cedar Tools" }));
    let (status, moved) = server.ask(&editor(), Method::PATCH, &path, body).await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let present = &moved["positions"]["present"];
    assert_eq!(present["company"]["name"], json!("Cedar Tools"));
    assert_eq!(present["from"], Value::Null);
}

#[tokio::test]
async fn a_position_that_cannot_be_is_said_with_its_place_and_nothing_is_kept() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let id = id_of(&ines);
    let theirs = json!({ "name": "Birch Boats" });
    let theirs = server.add_company(TOOLS, theirs).await;
    let companies = async || {
        let path = of_companies(BOATS, "/search");
        let (_, page) = server.post(&path, json!({})).await;
        page["companies"].as_array().expect("a list").len()
    };
    let before = companies().await;
    let long = "x".repeat(201);
    let ok = json!({ "company": { "name": "Cedar Tools" } });
    let cedar = |from: &str, to: Value| json!({ "company": { "name": "Cedar Tools" }, "from": from, "to": to });
    let cases = [
        (
            json!({ "present": { "role": long }, "earlier": [ok] }),
            (
                "present.role",
                "present.role must be shorter than or equal to 200 characters",
            ),
        ),
        (
            json!({ "present": { "to": "2024-01-31" }, "earlier": [ok] }),
            ("present.to", "must be left out where they work now"),
        ),
        (
            json!({ "earlier": [ok, { "role": "Buyer" }] }),
            ("earlier.1.company", "must say which company it was"),
        ),
        (
            json!({ "earlier": [cedar("2024", Value::Null)] }),
            ("earlier.0.from", "must be a day, such as 2026-12-01"),
        ),
        (
            json!({ "earlier": [ok, cedar("2024-02-01", json!("2024-01-31"))] }),
            ("earlier.1.to", "must not be before the first day"),
        ),
        (
            json!({ "present": { "role": "Buyer", "from": "2026-03-04" }, "earlier": [ok] }),
            ("present.from", "must not be in the future"),
        ),
        (
            json!({ "present": { "from": "2024-03-01" }, "earlier": [ok] }),
            ("present.from", "needs a company or a role"),
        ),
        (
            json!({ "earlier": [ok, { "company": { "id": company_of(&theirs) } }] }),
            ("earlier.1.company.id", "must be a company of this project"),
        ),
        (
            json!({ "earlier": [ok, { "company": { "site": "cedar" } }] }),
            (
                "earlier.1.company.site",
                "must be a public site, such as example.com",
            ),
        ),
        (
            json!({ "earlier": vec![ok.clone(); 21] }),
            ("earlier", "may hold at most 20"),
        ),
    ];
    for (input, expected) in cases {
        let (status, refused) = server.put(id, "positions", input).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(wrong(&refused), [expected]);
    }
    assert_eq!(companies().await, before, "Cedar Tools was never added");
}

#[tokio::test]
async fn what_somebody_looks_after_and_who_introduced_them_is_told_from_both_ends() {
    let server = server().await;
    let mut mia = a_customer("mia@example.com");
    mia["firstName"] = json!("Mia");
    let mia = server.add(BOATS, mia).await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let (mia, ines) = (id_of(&mia), id_of(&ines));
    let input = json!({
        "looksAfter": [" The booking page ", "the Booking page", "Prices"],
        "introducedBy": [{ "personId": mia }, { "personId": mia }, { "name": "Paul of the fair" }],
    });
    let saved = server.tell(ines, "relations", input.clone()).await;
    let expected = json!({
        "looksAfter": ["The booking page", "Prices"],
        "introducedBy": [
            { "personId": mia, "name": "Mia" },
            { "personId": null, "name": "Paul of the fair" },
        ],
        "introduced": [],
        "introducedCount": 0,
    });
    assert_eq!(saved["relations"], expected);
    let of_mia = server.read(mia).await;
    let introduced = json!([{ "personId": ines, "name": "ines@example.com" }]);
    assert_eq!(of_mia["relations"]["introduced"], introduced);
    assert_eq!(of_mia["relations"]["introducedBy"], json!([]));

    let changed_at = saved["person"]["changedAt"].clone();
    server.later(Duration::HOUR);
    let again = server.tell(ines, "relations", input).await;
    assert_eq!(again["relations"], expected);
    assert_eq!(again["person"]["changedAt"], changed_at, "nothing changed");
    let fewer = json!({ "looksAfter": ["Prices"], "introducedBy": [] });
    let fewer = server.tell(ines, "relations", fewer).await;
    assert_eq!(fewer["relations"]["looksAfter"], json!(["Prices"]));
    let of_mia = server.read(mia).await;
    assert_eq!(of_mia["relations"]["introduced"], json!([]));
}

#[tokio::test]
async fn a_relation_that_cannot_be_is_said_with_its_place() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let theirs = server.add(TOOLS, a_customer("mia@example.com")).await;
    let (id, theirs) = (id_of(&ines), id_of(&theirs));
    let cases = [
        (
            json!({ "looksAfter": ["Prices", " "], "introducedBy": [] }),
            ("looksAfter.1", "must not be empty"),
        ),
        (
            json!({ "looksAfter": [], "introducedBy": [{}] }),
            ("introducedBy.0.name", "must not be empty"),
        ),
        (
            json!({ "looksAfter": [], "introducedBy": [{ "personId": theirs }] }),
            (
                "introducedBy.0.personId",
                "must be a person of this project",
            ),
        ),
        (
            json!({ "looksAfter": [], "introducedBy": [{ "personId": id }] }),
            ("introducedBy.0.personId", "must be somebody else"),
        ),
        (
            json!({ "looksAfter": vec!["Prices"; 21], "introducedBy": [] }),
            ("looksAfter", "may hold at most 20"),
        ),
    ];
    for (input, expected) in cases {
        let (status, refused) = server.put(id, "relations", input).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(wrong(&refused), [expected]);
    }
}

#[tokio::test]
async fn a_company_belongs_to_another_and_never_to_itself() {
    let server = server().await;
    let add = async |name: &str| server.add_company(BOATS, json!({ "name": name })).await;
    let group = add("Example Group").await;
    let birch = add("Birch Boats").await;
    let dock = add("Birch Dock").await;
    let own = async |company: &Value, owner: Value| {
        let path = of_companies(BOATS, &format!("/{}", company_of(company)));
        let body = Some(json!({ "belongsTo": owner }));
        server.ask(&editor(), Method::PATCH, &path, body).await
    };
    let named = |company: &Value, name: &str| json!({ "id": company_of(company), "name": name, "site": null });
    let (status, saved) = own(&birch, json!(company_of(&group))).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let owner = &saved["company"]["belongsTo"];
    assert_eq!(*owner, named(&group, "Example Group"));
    let (status, _) = own(&dock, json!(company_of(&birch))).await;
    assert_eq!(status, StatusCode::OK);
    let path = of_companies(BOATS, &format!("/{}", company_of(&group)));
    let read = server.get(&path).await;
    assert_eq!(read["owns"], json!([named(&birch, "Birch Boats")]));

    let elsewhere = json!({ "name": "Cedar Tools" });
    let elsewhere = server.add_company(TOOLS, elsewhere).await;
    for (owner, sentence) in [
        (&group, "must not belong to this company itself"),
        (&dock, "must not belong to this company itself"),
        (&elsewhere, "must be a company of this project"),
    ] {
        let (status, refused) = own(&group, json!(company_of(owner))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(wrong(&refused), [("belongsTo", sentence)]);
    }
    let (status, alone) = own(&birch, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{alone}");
    assert_eq!(alone["company"]["belongsTo"], Value::Null);
}
