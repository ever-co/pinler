// SPDX-License-Identifier: Apache-2.0
//! The list of pairs that look like one, and "they are two".

use super::*;
use crate::jobs::COMPARE_PEOPLE;

const NEWS: &str = "ines+news@example.com";

impl Server {
    /// A night goes by, and every project in which something changed is compared.
    async fn a_night_goes_by(&self) {
        self.later(Duration::DAY);
        self.compare().await;
    }

    /// Runs the clock of the night and what it queued.
    async fn compare(&self) {
        let cx = self.host.context(&PeopleModule);
        let before = self.nights().len();
        for clock in PeopleModule.tasks() {
            clock.handler.run(&cx).await.expect("a night");
        }
        let declared = PeopleModule.jobs();
        let mut declared = declared.iter();
        let kind = declared.find(|one| one.kind == COMPARE_PEOPLE);
        let kind = kind.expect("its kind");
        for job in self.nights().split_off(before) {
            kind.handler.run(&cx, &job).await.expect("compared");
        }
    }

    fn nights(&self) -> Vec<ever_pinler_jobs::Job> {
        let mut jobs = self.host.jobs();
        jobs.retain(|job| job.kind == COMPARE_PEOPLE);
        jobs
    }

    async fn pairs(&self, project: Uuid, query: &str) -> Value {
        self.get(&of(project, &format!("/duplicates{query}"))).await
    }

    async fn apart(&self, project: Uuid, pair: &str) -> (StatusCode, Value) {
        let path = of(project, &format!("/duplicates/{pair}/different"));
        self.ask(&editor(), Method::POST, &path, None).await
    }
}

impl Server {
    /// What a person sees of a pair before they say that the two are different. Whoever asks gives its id and no more.
    async fn shown_of(&self, pair: &str) -> Vec<(String, Vec<String>)> {
        let list = self.pairs(BOATS, &format!("?pairId={pair}")).await;
        assert_eq!(
            (&list["next"], &list["number"]),
            (&Value::Null, &Value::Null)
        );
        seen_by(
            &named::pair("They are two."),
            &json!({ "pairId": pair }),
            &list,
        )
    }
}

/// People who are known by an address alone or by a login alone, each pair behind others of the list.
#[tokio::test]
async fn a_pair_is_found_by_its_id_whatever_stands_before_it() {
    const PAGE: &str = "https://code.example.org/birch";
    let server = server().await;
    // One page there is behind both.
    for host in ["example.org", "code.example.org"] {
        server.add(BOATS, a_login(host, PAGE)).await;
        server.later(Duration::SECOND);
    }
    let addresses = ["ines@example.com", NEWS];
    for address in addresses {
        server.add(BOATS, a_customer(address)).await;
        server.later(Duration::SECOND);
    }
    server.a_night_goes_by().await;
    let list = server.pairs(BOATS, "").await;
    let ids = list["pairs"].as_array().expect("pairs").iter();
    let ids: Vec<_> = ids
        .map(|pair| pair["id"].as_str().expect("an id"))
        .collect();
    let mut seen = Vec::new();
    for pair in &ids {
        seen.extend(server.shown_of(pair).await);
    }
    seen.sort_unstable();
    let both = [
        ("Addresses", addresses.to_vec()),
        ("Logins", vec![PAGE, PAGE]),
    ];
    assert_eq!(seen, shows(&both));
    let pair = ids[1].to_owned();

    let elsewhere = server.pairs(TOOLS, &format!("?pairId={pair}")).await;
    assert_eq!(elsewhere["pairs"], json!([]), "another project");
    let (status, _) = server.apart(BOATS, &pair).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(server.shown_of(&pair).await, [], "nobody has to decide it");
}

fn first_pair(list: &Value) -> &str {
    list["pairs"][0]["id"].as_str().expect("a pair")
}

#[tokio::test]
async fn whoever_is_there_twice_is_proposed_after_a_night_until_somebody_says_they_are_two() {
    let server = server().await;
    let ines = server.add(BOATS, a_customer("ines@example.com")).await;
    server.later(Duration::SECOND);
    let news = server.add(BOATS, a_customer(NEWS)).await;
    server.add(BOATS, a_customer("mia@example.com")).await;
    server.add(TOOLS, a_customer(NEWS)).await;
    assert_eq!(server.nights().len(), 0, "no change queues anything");
    let none = |compared_at: Value| json!({ "pairs": [], "next": null, "number": 0, "comparedAt": compared_at });
    assert_eq!(server.pairs(BOATS, "").await, none(Value::Null));

    server.a_night_goes_by().await;
    assert_eq!(server.nights().len(), 2, "one for each project");
    let first = json!("2026-03-03T09:00:01.000Z");
    assert_eq!(server.pairs(TOOLS, "").await, none(first.clone()));
    let list = server.pairs(BOATS, "").await;
    let expected = json!({
        "id": first_pair(&list),
        "reasons": ["mailbox"],
        "sure": true,
        "different": false,
        "foundAt": "2026-03-03T09:00:01.000Z",
        "people": [ines["person"], news["person"]],
        "companies": [],
    });
    assert_eq!(list["pairs"], json!([expected]));
    assert_eq!((&list["next"], &list["number"]), (&Value::Null, &json!(1)));
    assert_eq!(list["comparedAt"], first);

    let pair = first_pair(&list);
    let (status, refused) = server.apart(TOOLS, pair).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refused["message"], "Pair was not found.");
    for _ in 0..2 {
        let (status, kept) = server.apart(BOATS, pair).await;
        assert_eq!(status, StatusCode::OK, "{kept}");
        assert_eq!(
            (&kept["id"], &kept["different"]),
            (&json!(pair), &json!(true))
        );
        assert_eq!(server.pairs(BOATS, "").await, none(first.clone()));
    }
    // They have more in common by now, and still nobody asks again.
    let named = json!({ "firstName": "Ines", "lastName": "Ferrer", "company": "Birch Boats" });
    for person in [&ines, &news] {
        let path = of(BOATS, &format!("/{}", id_of(person)));
        let named = Some(named.clone());
        let (status, changed) = server.ask(&editor(), Method::PATCH, &path, named).await;
        assert_eq!(status, StatusCode::OK, "{changed}");
    }
    server.a_night_goes_by().await;
    let second = json!("2026-03-04T09:00:01.000Z");
    assert_eq!(server.pairs(BOATS, "").await, none(second));
    assert_eq!(server.nights().len(), 3, "nothing changed in the other one");
}

#[tokio::test]
async fn the_sure_pairs_come_first_a_page_at_a_time() {
    let server = server().await;
    let named = |address: &str, first: &str| {
        let mut person = a_customer(address);
        person["firstName"] = json!(first);
        person["lastName"] = json!("Ferrer");
        person["phone"] = json!("+34 555 010 020");
        person
    };
    server.add(BOATS, a_customer("tom@example.com")).await;
    server.add(BOATS, a_customer("tom+news@example.com")).await;
    server.add(BOATS, named("ines@example.com", "Ines")).await;
    server.add(BOATS, named("luis@example.com", "Luis")).await;
    server.add(BOATS, named("rosa@example.com", "Rosa")).await;
    server.a_night_goes_by().await;
    let (mut seen, mut query) = (Vec::new(), "?limit=1".to_owned());
    for number in [json!(3), Value::Null, Value::Null] {
        let page = server.pairs(BOATS, &query).await;
        assert_eq!(page["number"], number);
        let pairs = page["pairs"].as_array().expect("pairs");
        assert_eq!(pairs.len(), 1);
        seen.push((pairs[0]["sure"].clone(), pairs[0]["reasons"][0].clone()));
        let next = page["next"].as_str().unwrap_or_default();
        query = format!("?limit=1&after={next}");
    }
    assert_eq!(query, "?limit=1&after=", "that was the last page");
    let phone = (json!(false), json!("phone-and-family-name"));
    let mailbox = (json!(true), json!("mailbox"));
    assert_eq!(seen, [mailbox, phone.clone(), phone]);

    for (query, expected) in [
        ("?after=somewhere", StatusCode::UNPROCESSABLE_ENTITY),
        ("?limit=0", StatusCode::BAD_REQUEST),
        ("?of=pets", StatusCode::BAD_REQUEST),
    ] {
        let path = of(BOATS, &format!("/duplicates{query}"));
        let (status, refused) = server.ask(&editor(), Method::GET, &path, None).await;
        assert_eq!(status, expected, "{query}: {refused}");
    }
}

#[tokio::test]
async fn two_companies_of_one_name_are_a_pair_of_their_own_list() {
    let server = server().await;
    let birch = |site: &str| json!({ "name": "Birch Boats", "site": site });
    let first = server.add_company(BOATS, birch("birch.example.com")).await;
    let second = server.add_company(BOATS, birch("birch.example.org")).await;
    let cedar = json!({ "name": "Cedar Tools" });
    server.add_company(BOATS, cedar).await;
    server.a_night_goes_by().await;
    assert_eq!(server.pairs(BOATS, "").await["number"], 0);
    assert_eq!(server.pairs(BOATS, "?of=people").await["number"], 0);
    let list = server.pairs(BOATS, "?of=companies").await;
    assert_eq!(list["number"], 1);
    let pair = &list["pairs"][0];
    assert_eq!(pair["reasons"], json!(["name"]));
    assert_eq!(
        (&pair["sure"], &pair["people"]),
        (&json!(false), &json!([]))
    );
    let ids = pair["companies"].as_array().expect("two").iter();
    let ids: Vec<_> = ids.map(|one| one["id"].as_str()).collect();
    assert_eq!(ids, [Some(company_of(&first)), Some(company_of(&second))]);
    let both = [
        ("Companies", vec!["Birch Boats", "Birch Boats"]),
        ("Sites", vec!["birch.example.com", "birch.example.org"]),
    ];
    assert_eq!(server.shown_of(first_pair(&list)).await, shows(&both));
    let (status, _) = server.apart(BOATS, first_pair(&list)).await;
    assert_eq!(status, StatusCode::OK);
    server.a_night_goes_by().await;
    assert_eq!(server.pairs(BOATS, "?of=companies").await["number"], 0);
}
