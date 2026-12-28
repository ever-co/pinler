// SPDX-License-Identifier: Apache-2.0
//! The tags of a person and of a project.

use super::*;

impl Server {
    /// Gives somebody of the first project exactly these tags.
    async fn tag(&self, person: &str, tags: Value) -> (StatusCode, Value) {
        let path = of(BOATS, &format!("/{person}/tags"));
        let body = json!({ "tags": tags });
        self.ask(&editor(), Method::PUT, &path, Some(body)).await
    }

    /// The names of the tags of the first project, each with how many people have it.
    async fn counted(&self) -> Value {
        counts(&self.get(&of(BOATS, "/tags")).await)
    }
}

fn counts(tags: &Value) -> Value {
    let tags = tags.as_array().expect("a list").iter();
    tags.map(|tag| json!([tag["name"], tag["people"]]))
        .collect()
}

fn names(person: &Value) -> Vec<&str> {
    let tags = person["person"]["tags"].as_array().expect("tags").iter();
    tags.filter_map(|tag| tag["name"].as_str()).collect()
}

fn tag_named(tags: &Value, name: &str) -> String {
    let mut tags = tags.as_array().expect("a list").iter();
    let tag = tags.find(|tag| tag["name"] == json!(name));
    tag.expect("the tag")["id"]
        .as_str()
        .expect("an id")
        .to_owned()
}

#[tokio::test]
async fn a_person_has_exactly_the_tags_that_are_set() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let ines = id_of(&ines);
    let (status, tagged) = server.tag(ines, json!(["Press", " VIP ", "press"])).await;
    assert_eq!(status, StatusCode::OK, "{tagged}");
    assert_eq!(names(&tagged), ["Press", "VIP"]);
    let (_, tagged) = server.tag(ines, json!(["PRESS", "Boats"])).await;
    assert_eq!(names(&tagged), ["Boats", "Press"]);
    assert_eq!(
        server.counted().await,
        json!([["Boats", 1], ["Press", 1], ["VIP", 0]])
    );
    let (_, tagged) = server.tag(ines, json!([])).await;
    assert_eq!(names(&tagged), Vec::<&str>::new());

    let (status, refused) = server.tag(ines, json!([" "])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(wrong(&refused), [("tags", "must hold no empty tag")]);
    let many: Vec<String> = (0..51).map(|one| format!("tag {one}")).collect();
    let (status, _) = server.tag(ines, json!(many)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_tag_gets_another_name_and_everybody_keeps_it() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    let ines = id_of(&ines);
    server.tag(ines, json!(["Press", "VIP"])).await;
    let tags = server.get(&of(BOATS, "/tags")).await;
    let (press, vip) = (tag_named(&tags, "Press"), tag_named(&tags, "VIP"));
    let change = |tag: &str, body: Value| {
        let path = of(BOATS, &format!("/tags/{tag}"));
        let server = &server;
        async move {
            server
                .ask(&editor(), Method::PATCH, &path, Some(body))
                .await
        }
    };
    let (status, tags) = change(&press, json!({ "name": "Journalists" })).await;
    assert_eq!(status, StatusCode::OK, "{tags}");
    assert_eq!(counts(&tags), json!([["Journalists", 1], ["VIP", 1]]));
    // Only other capital letters are still the same tag.
    let (status, _) = change(&press, json!({ "name": "JOURNALISTS" })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, refused) = change(&press, json!({ "name": "vip" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], json!("tag_taken"));
    assert_eq!(refused["tag"], json!(vip));
    for body in [json!({}), json!({ "name": "News", "joinInto": vip })] {
        let (status, _) = change(&press, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let nobody = Uuid::from_u128(1).to_string();
    let (status, refused) = change(&nobody, json!({ "name": "News" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refused["message"], json!("Tag was not found."));
}

#[tokio::test]
async fn two_tags_become_one_and_nobody_has_it_twice() {
    let server = server().await;
    let mut people = Vec::new();
    for (address, tags) in [
        ("ines@example.com", json!(["Press"])),
        ("mia@example.com", json!(["Press", "Journalists"])),
        ("ada@example.com", json!(["Journalists"])),
    ] {
        let person = server.add(BOATS, a_customer(address)).await;
        let person = id_of(&person).to_owned();
        server.tag(&person, tags).await;
        people.push(person);
    }
    let before = server.host.events().len();
    let tags = server.get(&of(BOATS, "/tags")).await;
    let (press, stays) = (tag_named(&tags, "Press"), tag_named(&tags, "Journalists"));
    let path = of(BOATS, &format!("/tags/{press}"));
    let join = json!({ "joinInto": stays });
    let (status, tags) = server
        .ask(&editor(), Method::PATCH, &path, Some(join))
        .await;
    assert_eq!(status, StatusCode::OK, "{tags}");
    assert_eq!(counts(&tags), json!([["Journalists", 3]]));
    for person in &people {
        let read = server.get(&of(BOATS, &format!("/{person}"))).await;
        assert_eq!(names(&read), ["Journalists"]);
    }
    assert_eq!(server.host.events().len(), before, "nobody changed");

    let path = of(BOATS, &format!("/tags/{stays}"));
    let itself = json!({ "joinInto": stays });
    let (status, _) = server
        .ask(&editor(), Method::PATCH, &path, Some(itself))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server.ask(&editor(), Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(server.counted().await, json!([]));
    let read = server.get(&of(BOATS, &format!("/{}", people[0]))).await;
    assert_eq!(names(&read), Vec::<&str>::new());
    let (status, _) = server.ask(&editor(), Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// People and companies share the tags of a project, and each is counted by itself.
#[tokio::test]
async fn a_company_has_tags_too() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    server.tag(id_of(&ines), json!(["Press", "VIP"])).await;
    let birch = json!({ "name": "Birch Boats" });
    let birch = server.add_company(BOATS, birch).await;
    let path = of_companies(BOATS, &format!("/{}/tags", company_of(&birch)));
    let set = |tags: Value| {
        let (server, path) = (&server, &path);
        async move {
            let body = Some(json!({ "tags": tags }));
            server.ask(&editor(), Method::PUT, path, body).await
        }
    };
    let names = |company: &Value| -> Value {
        let tags = company["company"]["tags"].as_array().expect("tags").iter();
        tags.map(|tag| tag["name"].clone()).collect()
    };
    let counted = |tags: &Value| -> Value {
        let tags = tags.as_array().expect("a list").iter();
        tags.map(|tag| json!([tag["name"], tag["people"], tag["companies"]]))
            .collect()
    };
    let (status, tagged) = set(json!(["press", " Boats "])).await;
    assert_eq!(status, StatusCode::OK, "{tagged}");
    assert_eq!(names(&tagged), json!(["Boats", "Press"]));
    let tags = server.get(&of(BOATS, "/tags")).await;
    let expected = json!([["Boats", 0, 1], ["Press", 1, 1], ["VIP", 1, 0]]);
    assert_eq!(counted(&tags), expected);

    let (press, vip) = (tag_named(&tags, "Press"), tag_named(&tags, "VIP"));
    let join = Some(json!({ "joinInto": vip }));
    let tag = of(BOATS, &format!("/tags/{press}"));
    let (status, tags) = server.ask(&editor(), Method::PATCH, &tag, join).await;
    assert_eq!(status, StatusCode::OK, "{tags}");
    assert_eq!(counted(&tags), json!([["Boats", 0, 1], ["VIP", 1, 1]]));

    let (_, tagged) = set(json!(["Boats"])).await;
    assert_eq!(names(&tagged), json!(["Boats"]));
    let tags = server.get(&of(BOATS, "/tags")).await;
    assert_eq!(counted(&tags), json!([["Boats", 0, 1], ["VIP", 1, 0]]));
    let (status, refused) = set(json!([" "])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["message"], json!("Check the tags of this company."));
    assert_eq!(wrong(&refused), [("tags", "must hold no empty tag")]);
}

/// The tag of another project is none here.
#[tokio::test]
async fn no_project_changes_the_tags_of_another() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    server.tag(id_of(&ines), json!(["Press"])).await;
    let tags = server.get(&of(BOATS, "/tags")).await;
    let press = tag_named(&tags, "Press");
    assert_eq!(server.get(&of(TOOLS, "/tags")).await, json!([]));
    let path = of(TOOLS, &format!("/tags/{press}"));
    let rename = Some(json!({ "name": "News" }));
    for (method, body) in [(Method::PATCH, rename), (Method::DELETE, None)] {
        let (status, _) = server.ask(&editor(), method, &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(server.counted().await, json!([["Press", 1]]));
}
