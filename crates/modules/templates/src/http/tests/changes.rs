// SPDX-License-Identifier: Apache-2.0
//! Making, renaming, archiving and deleting, with each refusal.

use super::*;

#[tokio::test]
async fn what_cannot_be_made_is_refused_in_a_sentence() {
    let bench = Bench::new().await;
    bench.template("Spring launch").await;
    let taken = json!({ "name": "SPRING  Launch", "kind": "letter" });
    let refusal = bench.refusal(Method::POST, "", Some(taken)).await;
    let sentence = "A template with this name is here already. Choose another name.";
    assert_eq!(
        refusal,
        (409, "name_in_use".to_owned(), sentence.to_owned())
    );

    let wrong = [
        json!({ "name": " ", "kind": "e-mail" }),
        json!({ "name": "a".repeat(121), "kind": "e-mail" }),
        json!({ "name": "Two\nlines", "kind": "e-mail" }),
        json!({ "name": "Zero \u{0}", "kind": "e-mail" }),
        json!({ "name": "A confirmation", "kind": "confirmation" }),
        json!({ "name": "Long", "kind": "step", "description": "a".repeat(501) }),
        json!({ "name": "Bell", "kind": "step", "description": "a \u{7}" }),
        json!({ "name": "Goal", "kind": "step", "goal": "a".repeat(61) }),
        json!({ "name": "Language", "kind": "step", "language": "German" }),
        json!({ "name": "More", "kind": "step", "subject": "Hello" }),
    ];
    for input in wrong {
        let (status, _, sentence) = bench.refusal(Method::POST, "", Some(input.clone())).await;
        assert!(status == 400, "{input}: {status} {sentence}");
    }
    assert_eq!(bench.names("").await, ["Spring launch"]);

    let edge = json!({
        "name": "a".repeat(120),
        "kind": "step",
        "description": "a\n".repeat(250),
        "goal": "a".repeat(60),
        "language": "pt-BR",
    });
    bench.done(Method::POST, "", Some(edge)).await;
}

#[tokio::test]
async fn a_change_keeps_what_it_leaves_out_and_names_who_was_faster() {
    let bench = Bench::new().await;
    let input = json!({ "name": "Spring", "kind": "e-mail", "goal": "launch" });
    let made = bench.done(Method::POST, "", Some(input)).await;
    let path = format!("/{}", id_of(&made));
    let rename = json!({ "revision": 1, "name": "Spring 2026" });
    let renamed = bench.done(Method::PATCH, &path, Some(rename.clone())).await;
    assert_eq!(renamed["name"], "Spring 2026");
    assert_eq!(renamed["goal"], "launch");
    assert_eq!(renamed["revision"], 2);

    let jo = works_as(&jo(), Role::Editor);
    let (status, refused) = bench.call(&jo, Method::PATCH, &path, Some(rename)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["code"], "changed_elsewhere");
    let sentence = "Maria changed this at 09:00 UTC, while you were writing.";
    assert_eq!(refused["message"], sentence);

    let clear = json!({ "revision": 2, "goal": null, "name": null });
    let (status, cleared) = bench.call(&jo, Method::PATCH, &path, Some(clear)).await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["goal"], Value::Null);
    assert_eq!(
        cleared["name"], "Spring 2026",
        "a null name counts as left out"
    );
    assert_eq!(cleared["changedBy"]["name"], "Jo");

    let absent = json!({ "revision": 3, "language": "fr" });
    let (status, code, sentence) = bench.refusal(Method::PATCH, &path, Some(absent)).await;
    assert_eq!((status, code.as_str()), (400, "validation_failed"));
    assert_eq!(sentence, "Check the template.");

    bench.template("Summer").await;
    let taken = json!({ "revision": 3, "name": "summer" });
    let (status, code, _) = bench.refusal(Method::PATCH, &path, Some(taken)).await;
    assert_eq!((status, code.as_str()), (409, "name_in_use"));
}

#[tokio::test]
async fn an_archived_template_comes_back_unless_its_name_is_taken() {
    let bench = Bench::new().await;
    let first = bench.template("Spring").await;
    let chosen = json!({ "templates": [first["id"], first["id"]] });
    let archived = bench
        .done(Method::POST, "/archive", Some(chosen.clone()))
        .await;
    assert_eq!(archived["templates"].as_array().map(Vec::len), Some(1));
    assert_eq!(archived["templates"][0]["archivedAt"], NOW);
    assert_eq!(archived["changed"], json!([first["id"]]));
    let again = bench
        .done(Method::POST, "/archive", Some(chosen.clone()))
        .await;
    assert_eq!(again["templates"], archived["templates"]);
    assert_eq!(again["changed"], json!([]), "it changes nothing");

    let second = bench.template("Spring").await;
    let (status, code, _) = bench
        .refusal(Method::POST, "/restore", Some(chosen.clone()))
        .await;
    assert_eq!((status, code.as_str()), (409, "name_in_use"));
    let path = format!("/{}", id_of(&second));
    bench.done(Method::DELETE, &path, None).await;
    let restored = bench.done(Method::POST, "/restore", Some(chosen)).await;
    assert_eq!(restored["templates"][0]["archivedAt"], Value::Null);
    assert_eq!(bench.names("").await, ["Spring"]);

    let unknown = json!({ "templates": [first["id"], Uuid::from_u128(1)] });
    for step in ["/archive", "/restore"] {
        let refusal = bench
            .refusal(Method::POST, step, Some(unknown.clone()))
            .await;
        let sentence = "Template was not found.".to_owned();
        assert_eq!(refusal, (404, "not_found".to_owned(), sentence));
    }
    assert_eq!(bench.names("").await, ["Spring"], "all of them or none");
}

#[tokio::test]
async fn a_text_with_a_yes_stays_and_another_one_goes_with_its_drafts() {
    let bench = Bench::new().await;
    let approved = bench.template("Approved").await;
    bench.approve(&approved).await;
    let path = format!("/{}", id_of(&approved));
    let refusal = bench.refusal(Method::DELETE, &path, None).await;
    let sentence = "This text was approved or sent, so its history stays. Archive it instead.";
    assert_eq!(
        refusal,
        (409, "has_history".to_owned(), sentence.to_owned())
    );

    let draft = bench.template("Draft").await;
    let path = format!("/{}", id_of(&draft));
    let (status, _) = bench.call(&bench.writer, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, code, _) = bench.refusal(Method::GET, &path, None).await;
    assert_eq!((status, code.as_str()), (404, "not_found"));
    let txn = first_workspace(&bench.database).await;
    let left = text::Entity::find().filter(text::Column::ItemId.eq(id_of(&draft)));
    assert_eq!(left.count(txn.conn()).await.expect("a count"), 0);
}

#[tokio::test]
async fn the_text_of_an_audience_is_changed_on_the_page_of_the_audience() {
    let bench = Bench::new().await;
    let confirmation = bench.text_of_an_audience().await;
    let path = format!("/{confirmation}");
    let chosen = json!({ "templates": [confirmation] });
    let steps = [
        (
            Method::PATCH,
            path.clone(),
            json!({ "revision": 1, "goal": "a" }),
        ),
        (Method::DELETE, path.clone(), json!({})),
        (Method::POST, format!("{path}/copy"), json!({})),
        (Method::POST, "/archive".to_owned(), chosen.clone()),
        (Method::POST, "/restore".to_owned(), chosen),
    ];
    for (method, path, body) in steps {
        let (status, refused) = bench.call(&bench.writer, method, &path, Some(body)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}");
        assert_eq!(refused["code"], "belongs_elsewhere", "{path}");
        let sentence = "This text belongs to Product news. Change it there.";
        assert_eq!(refused["message"], sentence);
        let address = format!("subscribers/audiences/{NEWSLETTER}");
        assert_eq!(refused["address"], address);
    }
    let read = bench.done(Method::GET, &path, None).await;
    assert_eq!(read["belongsTo"]["title"], "Product news");
}
