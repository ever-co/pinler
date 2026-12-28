// SPDX-License-Identifier: Apache-2.0
//! Copies, in the same project and into another one.

use super::*;

#[tokio::test]
async fn a_copy_has_the_words_and_no_yes() {
    let bench = Bench::new().await;
    let first = bench.template("Launch").await;
    bench.write(&first, "We are live").await;
    bench.approve(&first).await;
    let path = format!("/{}/copy", id_of(&first));
    let copy = bench.done(Method::POST, &path, None).await;
    assert_eq!(copy["name"], "Launch 2");
    assert_eq!(copy["languages"][0]["state"], "draft");
    assert_eq!(copy["languages"][0]["approvedVersion"], Value::Null);
    assert_eq!(copy["revision"], 1);
    let txn = first_workspace(&bench.database).await;
    let draft = draft_of(&txn, id_of(&copy)).await;
    assert_eq!(
        draft.subject,
        json!([{ "words": { "text": "We are live" } }])
    );
    assert_eq!((draft.revision, draft.approved_version_id), (1, None));
    let versions = version::Entity::find().filter(version::Column::ItemId.eq(id_of(&copy)));
    assert_eq!(versions.count(txn.conn()).await.expect("a count"), 0);
    drop(txn);

    let named = json!({ "name": "Relaunch" });
    let named = bench.done(Method::POST, &path, Some(named)).await;
    assert_eq!(named["name"], "Relaunch");
    let taken = json!({ "name": "relaunch" });
    let (status, code, _) = bench.refusal(Method::POST, &path, Some(taken)).await;
    assert_eq!((status, code.as_str()), (409, "name_in_use"));
    let third = bench.done(Method::POST, &path, None).await;
    assert_eq!(third["name"], "Launch 3");
}

#[tokio::test]
async fn templates_of_another_project_come_as_drafts_in_the_order_asked() {
    let bench = Bench::new().await;
    let there = |name: &str| {
        let input = json!({ "name": name, "kind": "step", "language": "fr" });
        request(bench.other_project, Method::POST, "", Some(input))
    };
    let mut chosen = Vec::new();
    for name in ["Welcome", "Launch"] {
        let answer = bench
            .host
            .send(&TemplatesModule, Some(&bench.writer), there(name));
        let (status, made) = answer_of(answer.await).await;
        assert_eq!(status, StatusCode::CREATED, "{made}");
        chosen.push(made["id"].clone());
    }
    bench.template("launch").await;
    let input = json!({ "from": bench.other_project.uuid(), "templates": chosen });
    let copies = bench.done(Method::POST, "/copy-from", Some(input)).await;
    assert_eq!(names_of(&copies), ["Welcome", "Launch 2"]);
    let copy = &copies["templates"][0];
    assert_eq!(copy["projectId"], json!(bench.project.uuid()));
    assert_eq!(copy["languages"][0]["language"], "fr");
    assert_eq!(bench.names("").await.len(), 3);
}

#[tokio::test]
async fn only_templates_of_the_named_project_can_be_copied() {
    let bench = Bench::new().await;
    let here = bench.template("Launch").await;
    let [_, birch] = two_workspaces();
    let foreign = add_project(&bench.projects, &bench.ids, &birch, "en");
    let cases = [
        (bench.project, 400, "validation_failed"),
        (bench.other_project, 404, "not_found"),
        (foreign, 404, "not_found"),
    ];
    for (from, expected, code) in cases {
        let input = json!({ "from": from.uuid(), "templates": [here["id"]] });
        let (status, said, _) = bench.refusal(Method::POST, "/copy-from", Some(input)).await;
        assert_eq!((status, said.as_str()), (expected, code));
    }
}
