// SPDX-License-Identifier: Apache-2.0
//! The fields a project has of its own.

use super::*;

impl Server {
    async fn make(&self, field: Value) -> (StatusCode, Value) {
        self.post(&of(BOATS, "/fields"), field).await
    }

    async fn change(&self, key: &str, change: Value) -> (StatusCode, Value) {
        let path = of(BOATS, &format!("/fields/{key}"));
        self.ask(&editor(), Method::PATCH, &path, Some(change))
            .await
    }

    async fn remove(&self, key: &str) -> (StatusCode, Value) {
        let path = of(BOATS, &format!("/fields/{key}"));
        self.ask(&editor(), Method::DELETE, &path, None).await
    }

    /// The fields of the first project, each with how many people have a value in it.
    async fn listed(&self) -> Value {
        let fields = self.get(&of(BOATS, "/fields")).await;
        let fields = fields.as_array().expect("a list").iter();
        fields
            .map(|field| json!([field["key"], field["people"]]))
            .collect()
    }

    async fn own_fields(&self, person: &str) -> Value {
        let person = self.get(&of(BOATS, &format!("/{person}"))).await;
        person["person"]["ownFields"].clone()
    }

    /// Runs what was queued and is due by now.
    async fn run_due_jobs(&self) -> usize {
        let cx = self.host.context(&PeopleModule);
        let jobs = self.host.jobs();
        for job in &jobs {
            let declared = PeopleModule.jobs();
            let mut declared = declared.iter();
            let kind = declared.find(|one| one.kind == job.kind).expect("its kind");
            kind.handler.run(&cx, job).await.expect("it ran");
        }
        jobs.len()
    }
}

fn a_field(label: &str, kind: &str) -> Value {
    json!({ "label": label, "kind": kind })
}

#[tokio::test]
async fn a_field_takes_only_values_of_its_kind() {
    let server = server().await;
    let (status, made) = server.make(a_field(" Contract  end ", "day")).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let expected = json!({
        "key": "contract_end",
        "name": "people.own-contract-end",
        "label": "Contract end",
        "kind": "day",
        "choices": [],
        "people": 0,
    });
    assert_eq!(made, expected);
    let choices = json!({ "label": "Plan", "kind": "choice", "choices": ["Solo", "Team"] });
    server.make(choices).await;
    let mut person = a_customer("ines@example.com");
    person["ownFields"] = json!({ "contract_end": "next year", "plan": "Gold", "seats": "5" });
    let (status, refused) = server.post(&of(BOATS, ""), person.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        wrong(&refused),
        [
            (
                "ownFields.contract_end",
                "must be a day, such as 2026-12-01"
            ),
            ("ownFields.plan", "must be one of its choices"),
        ]
    );
    person["ownFields"] = json!({ "contract_end": " 2027-01-31 ", "plan": "Team", "seats": "5" });
    let ines = server.add(BOATS, person).await;
    let expected = json!({ "contract_end": "2027-01-31", "plan": "Team", "seats": "5" });
    assert_eq!(server.own_fields(id_of(&ines)).await, expected);
    // A field nobody made holds a text and is made with its first value.
    let listed = server.listed().await;
    assert_eq!(
        listed,
        json!([["contract_end", 1], ["plan", 1], ["seats", 1]])
    );
}

#[tokio::test]
async fn a_field_gets_another_label_and_other_choices() {
    let server = server().await;
    let plan = json!({ "label": "Plan", "kind": "choice", "choices": ["Solo", "Team"] });
    server.make(plan).await;
    server.make(a_field("Seats", "number")).await;
    let mut person = a_customer("ines@example.com");
    person["ownFields"] = json!({ "plan": "Solo" });
    let ines = server.add(BOATS, person).await;
    let change = json!({ "label": "Product", "choices": ["Team", "Company"] });
    let (status, plan) = server.change("plan", change).await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    assert_eq!(plan["label"], json!("Product"));
    assert_eq!(plan["choices"], json!(["Team", "Company"]));
    let kept = server.own_fields(id_of(&ines)).await;
    assert_eq!(kept, json!({ "plan": "Solo" }), "who has it keeps it");

    for (key, change, expected) in [
        (
            "plan",
            json!({ "label": "SEATS" }),
            ("label", "is the name of another field here"),
        ),
        (
            "plan",
            json!({ "label": " " }),
            ("label", "must be 1 to 80 characters"),
        ),
        (
            "seats",
            json!({ "choices": ["1"] }),
            ("choices", "are only for a field of the kind choice"),
        ),
    ] {
        let (status, refused) = server.change(key, change).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(wrong(&refused), [expected]);
    }
    let (status, refused) = server.make(a_field("seats", "day")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        wrong(&refused),
        [("label", "is the name of another field here")]
    );
    for (status, refused) in [
        server.change("nothing", json!({ "label": "News" })).await,
        server.remove("nothing").await,
    ] {
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(refused["message"], json!("Field was not found."));
    }
}

#[tokio::test]
async fn a_removed_field_comes_back_within_a_week_and_is_gone_after_it() {
    let server = server().await;
    server.make(a_field("Plan", "text")).await;
    let mut person = a_customer("ines@example.com");
    person["ownFields"] = json!({ "plan": "Team" });
    let ines = server.add(BOATS, person).await;
    let ines = id_of(&ines);

    let (status, removed) = server.remove("plan").await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let expected = json!({ "people": 1, "keptUntil": "2026-03-09T09:00:00.000Z" });
    assert_eq!(removed, expected);
    assert_eq!(server.listed().await, json!([]));
    assert_eq!(server.own_fields(ines).await, json!({}));
    let known = server.get(&of(BOATS, &format!("/{ines}/facts"))).await;
    assert!(!known.to_string().contains("Team"), "{known}");
    server.later(Duration::days(6));
    assert_eq!(server.run_due_jobs().await, 1);
    let (_, back) = server.make(a_field("plan", "text")).await;
    assert_eq!(back["people"], json!(1), "the values came back");
    assert_eq!(server.own_fields(ines).await, json!({ "plan": "Team" }));

    // Another kind of value is another field.
    server.remove("plan").await;
    let (_, other) = server.make(a_field("Plan", "number")).await;
    assert_eq!(other["key"], json!("plan_2"));
    server.later(Duration::days(8));
    assert_eq!(server.run_due_jobs().await, 2);
    server.remove("plan_2").await;
    let (_, new) = server.make(a_field("Plan", "text")).await;
    assert_eq!(new["key"], json!("plan"));
    assert_eq!(new["people"], json!(0), "nothing came back");
    assert_eq!(server.own_fields(ines).await, json!({}));
}

/// A key stays when the label changes, so what comes back goes by what people read.
#[tokio::test]
async fn a_new_field_never_shows_the_values_of_another_one() {
    let server = server().await;
    server.make(a_field("Plan", "text")).await;
    let mut person = a_customer("ines@example.com");
    person["ownFields"] = json!({ "plan": "Kayak" });
    let ines = server.add(BOATS, person).await;
    let ines = id_of(&ines);
    server.change("plan", json!({ "label": "Product" })).await;
    server.remove("plan").await;
    let (_, plan) = server.make(a_field("Plan", "text")).await;
    assert_eq!(plan["key"], json!("plan_2"));
    assert_eq!(plan["people"], json!(0));
    assert_eq!(server.own_fields(ines).await, json!({}));
    let (_, product) = server.make(a_field("product", "text")).await;
    assert_eq!(product["key"], json!("plan"));
    assert_eq!(product["people"], json!(1));
    let values = server.own_fields(ines).await;
    assert_eq!(values, json!({ "plan": "Kayak" }));
}

/// Nobody brings a field back for everybody by writing a value into it.
#[tokio::test]
async fn no_value_goes_into_a_removed_field() {
    let server = server().await;
    server.make(a_field("Contract end", "day")).await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let path = of(BOATS, &format!("/{}", id_of(&ines)));
    server.remove("contract_end").await;
    for value in ["next year", "2027-01-31"] {
        let fields = json!({ "contract_end": value });
        let mut mia = a_customer("mia@example.com");
        mia["ownFields"] = fields.clone();
        let change = json!({ "ownFields": fields });
        for (status, refused) in [
            server.post(&of(BOATS, ""), mia).await,
            server
                .ask(&editor(), Method::PATCH, &path, Some(change))
                .await,
        ] {
            assert_eq!(status, StatusCode::BAD_REQUEST, "{value}");
            let sentence = "belongs to the field Contract end, which was removed";
            assert_eq!(wrong(&refused), [("ownFields.contract_end", sentence)]);
        }
    }
    assert_eq!(server.listed().await, json!([]));
}

#[tokio::test]
async fn a_project_has_at_most_fifty() {
    let server = server().await;
    for one in 1..=50 {
        let (status, made) = server.make(a_field(&format!("Field {one}"), "text")).await;
        assert_eq!(status, StatusCode::CREATED, "{made}");
    }
    let (status, refused) = server.make(a_field("One more", "text")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let too_many = "would give the project more than 50 fields";
    assert_eq!(wrong(&refused), [("label", too_many)]);
    let mut person = a_customer("ines@example.com");
    person["ownFields"] = json!({ "one_more": "x" });
    let (status, refused) = server.post(&of(BOATS, ""), person).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(wrong(&refused), [("ownFields", too_many)]);
    server.remove("field_7").await;
    let (status, _) = server.make(a_field("One more", "text")).await;
    assert_eq!(status, StatusCode::CREATED);
}
