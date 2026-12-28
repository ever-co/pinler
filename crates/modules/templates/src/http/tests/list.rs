// SPDX-License-Identifier: Apache-2.0
//! The list with its views and filters, one template, and the fields.

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use sea_orm::EntityTrait as _;

use super::texts::{path_of, save, words};
use super::*;
use crate::tables::item;
use crate::tables::tests::{a_draft, an_item};

#[tokio::test]
async fn a_new_template_has_an_empty_draft_in_the_language_of_its_project() {
    let bench = Bench::new().await;
    let input = json!({
        "name": "  Spring   launch ",
        "kind": "e-mail",
        "description": "For the people who tried it.",
        "goal": "launch",
    });
    let made = bench.done(Method::POST, "", Some(input)).await;
    let maria = json!({ "kind": "person", "name": "Maria" });
    let expected = json!({
        "id": made["id"],
        "projectId": bench.project.uuid(),
        "kind": "e-mail",
        "name": "Spring   launch",
        "description": "For the people who tried it.",
        "goal": "launch",
        "language": "de",
        "languages": [{
            "language": "de",
            "state": "draft",
            "approvedVersion": null,
            "revision": 1,
            "changedBy": maria,
            "changedAt": NOW,
        }],
        "belongsTo": null,
        "revision": 1,
        "archivedAt": null,
        "createdAt": NOW,
        "changedBy": maria,
        "changedAt": NOW,
    });
    assert_eq!(made, expected);
    let path = format!("/{}", id_of(&made));
    assert_eq!(bench.done(Method::GET, &path, None).await, made);
    let list = bench.done(Method::GET, "", None).await;
    let goals = json!([{ "goal": "launch", "templates": 1 }]);
    assert_eq!(
        list,
        json!({ "templates": [made], "total": 1, "goals": goals })
    );
}

#[tokio::test]
async fn a_text_says_whether_the_approved_version_is_what_it_says() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = format!("/{}", id_of(&template));
    bench.approve(&template).await;
    let read = bench.done(Method::GET, &path, None).await;
    assert_eq!(read["languages"][0]["state"], "approved");
    assert_eq!(read["languages"][0]["approvedVersion"]["number"], 1);
    assert_eq!(bench.names("?view=waiting").await, Vec::<String>::new());
    let text = save(1, &words("Spring is here"));
    bench
        .done(Method::PUT, &path_of(&template, "de"), text)
        .await;
    let read = bench.done(Method::GET, &path, None).await;
    assert_eq!(read["languages"][0]["state"], "approved-with-newer-draft");
    bench.template("Not written yet").await;
    assert_eq!(
        bench.names("?view=waiting").await,
        Vec::<String>::new(),
        "nobody asked for a yes"
    );
    let versions = format!("{path}/versions");
    bench.done(Method::POST, &versions, None).await;
    assert_eq!(bench.names("?view=waiting").await, ["Spring"]);
}

#[tokio::test]
async fn each_view_and_filter_shows_its_templates() {
    let bench = Bench::new().await;
    let letter = json!({
        "name": "Hello from Slotwise",
        "kind": "letter",
        "description": "100% personal",
        "goal": "outreach",
        "language": "en",
    });
    bench.done(Method::POST, "", Some(letter)).await;
    let old = bench.template("Winter").await;
    bench.template("Summer").await;
    let old = json!({ "templates": [old["id"]] });
    bench.done(Method::POST, "/archive", Some(old)).await;
    bench.text_of_an_audience().await;

    let mut all = bench.names("").await;
    all.sort();
    assert_eq!(all, ["Hello from Slotwise", "Summer"]);
    assert_eq!(bench.names("?view=archived").await, ["Winter"]);
    assert_eq!(bench.names("?kind=letter").await, ["Hello from Slotwise"]);
    assert_eq!(bench.names("?language=de").await, ["Summer"]);
    assert_eq!(bench.names("?language=fr").await, Vec::<String>::new());
    assert_eq!(bench.names("?goal=outreach").await, ["Hello from Slotwise"]);
    assert_eq!(bench.names("?search=SUMM").await, ["Summer"]);
    assert_eq!(
        bench.names("?search=0%25%20pers").await,
        ["Hello from Slotwise"]
    );
    assert_eq!(bench.names("?search=%25").await, ["Hello from Slotwise"]);
    assert_eq!(bench.names("?search=_").await, Vec::<String>::new());

    let filtered = bench.done(Method::GET, "?goal=outreach", None).await;
    assert_eq!(filtered["total"], 1);
    let goals = json!([
        { "goal": null, "templates": 1 },
        { "goal": "outreach", "templates": 1 },
    ]);
    assert_eq!(filtered["goals"], goals, "what another goal would show");

    let of_audiences = bench.done(Method::GET, "?view=audience", None).await;
    assert_eq!(of_audiences["total"], 1);
    let confirmation = &of_audiences["templates"][0];
    assert_eq!(confirmation["kind"], "confirmation");
    let owner = json!({
        "title": "Product news",
        "address": format!("subscribers/audiences/{NEWSLETTER}"),
    });
    assert_eq!(confirmation["belongsTo"], owner);
}

/// A person who says yes to a change of several templates reads their names, wherever they are.
#[tokio::test]
async fn chosen_templates_come_whether_they_are_archived_or_not() {
    let bench = Bench::new().await;
    let mut ids = Vec::new();
    for number in 0..60 {
        ids.push(bench.template(&format!("Spring {number}")).await["id"].clone());
    }
    bench.template("Summer").await;
    let old = json!({ "templates": [ids[0]] });
    bench.done(Method::POST, "/archive", Some(old)).await;

    let named = |ids: &[Value]| {
        let ids = ids.iter().map(|id| id.as_str().expect("an id"));
        let ids: Vec<String> = ids.map(|id| format!("templates={id}")).collect();
        format!("?{}", ids.join("&"))
    };
    let all = bench.names(&named(&ids)).await;
    assert_eq!(all.len(), 60, "more than a usual answer has");
    assert!(all.contains(&"Spring 0".to_owned()), "the archived one");
    assert!(!all.contains(&"Summer".to_owned()));
    let live = format!("{}&view=all", named(&ids[..2]));
    assert_eq!(bench.names(&live).await, ["Spring 1"]);
    let unknown = json!(SystemIds.next());
    assert_eq!(bench.names(&named(&[unknown])).await, Vec::<String>::new());
    let many = vec![ids[0].clone(); 101];
    let (status, _) = bench
        .call(&bench.writer, Method::GET, &named(&many), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_list_of_500_templates_costs_what_a_list_of_one_costs() {
    let database = database().await;
    let (db, sent) = database.app_counted().await;
    let bench = Bench::on(database, db);
    bench.template("The first").await;
    drop(sent.take());
    bench.names("?limit=200").await;
    let for_one = sent.take();

    let txn = first_workspace(&bench.database).await;
    let mut items = Vec::new();
    let mut drafts = Vec::new();
    for number in 1..500 {
        let id = SystemIds.next();
        items.push(item::ActiveModel {
            id: Set(id),
            project_id: Set(bench.project.uuid()),
            ..an_item(&txn, &format!("Number {number}"))
        });
        for language in ["de", "en"] {
            drafts.push(text::ActiveModel {
                language: Set(language.to_owned()),
                ..a_draft(&txn, id)
            });
        }
    }
    let items = item::Entity::insert_many(items);
    items.exec(txn.conn()).await.expect("the templates");
    let drafts = text::Entity::insert_many(drafts);
    drafts.exec(txn.conn()).await.expect("their texts");
    txn.commit().await.expect("kept");

    drop(sent.take());
    let mut seen = Vec::new();
    for offset in [0, 200, 400] {
        let part = format!("?limit=200&offset={offset}");
        let list = bench.done(Method::GET, &part, None).await;
        assert_eq!(list["total"], 500);
        seen.extend(names_of(&list));
        assert_eq!(sent.take(), for_one, "the same statements");
    }
    assert_eq!(seen.len(), 500);
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 500, "each of them once");
    let queries = for_one.iter().filter(|one| one.contains("templates_items"));
    assert_eq!(
        queries.count(),
        2,
        "the templates, and the counts of the goals"
    );

    let one_more = json!({ "name": "One more", "kind": "step" });
    let refusal = bench.refusal(Method::POST, "", Some(one_more)).await;
    let sentence = "This project has 500 templates. Archive some first.";
    assert_eq!(
        refusal,
        (409, "limit_reached".to_owned(), sentence.to_owned())
    );
}

#[tokio::test]
async fn the_fields_are_those_the_kind_of_text_has_values_for() {
    let bench = Bench::new().await;
    let fields = bench.done(Method::GET, "/fields?kind=letter", None).await;
    let first = json!({
        "name": "contact.first_name",
        "title": "First name",
        "example": "Maria",
        "holds": "words",
        "canBeEmpty": true,
    });
    assert_eq!(fields["fields"][0], first);
    assert_eq!(fields["fields"].as_array().map(Vec::len), Some(6));
    let all = bench.done(Method::GET, "/fields", None).await;
    let all = all["fields"].as_array().expect("a list");
    let confirm = all.iter().find(|field| field["name"] == "links.confirm");
    assert_eq!(confirm.expect("the link")["holds"], "address");
}
