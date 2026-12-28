// SPDX-License-Identifier: Apache-2.0
//! Where the articles of a project live on its site, as the old server answered
//! (`tests/golden/api/content-site.jsonl`).

use super::*;

const SITE: &str = "site";
const NEEDS_ADDRESS: &str =
    "IndexNow needs the article address. Set the address first, or turn IndexNow off.";

fn address(text: impl Into<Value>) -> Value {
    json!({ "articleAddress": text.into() })
}

#[tokio::test]
async fn the_article_address_sits_on_the_project_domain_with_the_slug_in_its_path() {
    let plan = plan().await;
    let empty = json!({
        "articleAddress": null, "indexNow": false, "indexNowKey": null, "keyLocation": null, "updatedAt": null,
    });
    assert_eq!(plan.done(Method::GET, SITE, None).await, empty);

    let once = "Put {slug} once in the address, where the article slug goes.";
    for (written, sentence) in [
        ("https://slotwise.example.com/blog/", once),
        (
            "https://elsewhere.example.org/blog/{slug}",
            "Use an address on slotwise.example.com, the domain of this project.",
        ),
        (
            "blog/{slug}",
            "Enter the full address, starting with https://.",
        ),
    ] {
        let refused = plan
            .refusal(Method::PATCH, SITE, Some(address(written)))
            .await;
        assert_eq!(refused, (400, sentence.to_owned()), "{written}");
    }
    assert_eq!(
        plan.done(Method::GET, SITE, None).await,
        empty,
        "nothing was kept"
    );

    let kept = "https://www.slotwise.example.com/blog/{slug}";
    let spaces = Some(address(format!("  {kept}  ")));
    let saved = plan.done(Method::PATCH, SITE, spaces).await;
    let expected = json!({
        "articleAddress": kept, "indexNow": false, "indexNowKey": null, "keyLocation": null, "updatedAt": NOW,
    });
    assert_eq!(saved, expected);
    let same = plan.done(Method::PATCH, SITE, Some(json!({}))).await;
    assert_eq!(same["articleAddress"], kept, "what is left out stays");
    for nothing in [json!(""), Value::Null] {
        plan.done(Method::PATCH, SITE, Some(address(kept))).await;
        let cleared = plan.done(Method::PATCH, SITE, Some(address(nothing))).await;
        assert_eq!(cleared["articleAddress"], Value::Null);
    }
}

#[tokio::test]
async fn index_now_needs_the_address_and_keeps_one_key_the_site_shows_at_its_root() {
    let plan = plan().await;
    let turned = |on: bool| Some(json!({ "indexNow": on }));
    let refused = plan.refusal(Method::PATCH, SITE, turned(true)).await;
    assert_eq!(refused, (400, NEEDS_ADDRESS.to_owned()));

    let both = json!({ "articleAddress": "https://www.slotwise.example.com/blog/{slug}", "indexNow": true });
    let on = plan.done(Method::PATCH, SITE, Some(both)).await;
    let key = on["indexNowKey"].as_str().expect("a key").to_owned();
    assert_eq!(key.len(), 32);
    assert!(
        key.chars()
            .all(|sign| sign.is_ascii_hexdigit() && !sign.is_ascii_uppercase())
    );
    let location = format!("https://www.slotwise.example.com/{key}.txt");
    assert_eq!(on["keyLocation"], location);

    let refused = plan
        .refusal(Method::PATCH, SITE, Some(address(Value::Null)))
        .await;
    assert_eq!(refused, (400, NEEDS_ADDRESS.to_owned()));
    let off = plan.done(Method::PATCH, SITE, turned(false)).await;
    assert_eq!(
        (&off["indexNow"], &off["indexNowKey"]),
        (&json!(false), &json!(key))
    );
    let again = plan.done(Method::PATCH, SITE, turned(true)).await;
    assert_eq!(
        again["indexNowKey"], key,
        "the file on the site stays valid"
    );
}

#[tokio::test]
async fn two_first_saves_at_once_both_count() {
    let plan = plan().await;
    let kept = "https://slotwise.example.com/blog/{slug}";
    let (one, other) = tokio::join!(
        plan.done(Method::PATCH, SITE, Some(address(kept))),
        plan.done(Method::PATCH, SITE, Some(json!({ "indexNow": false }))),
    );
    assert_eq!(one["articleAddress"], kept);
    assert_eq!(other["indexNow"], json!(false));
    let site = plan.done(Method::GET, SITE, None).await;
    assert_eq!(site["articleAddress"], kept);
}

#[tokio::test]
async fn another_workspace_neither_reads_nor_changes_the_site() {
    let plan = plan().await;
    let [_, birch] = two_workspaces();
    let stranger = Principal {
        workspace: birch,
        caller: Caller::LocalOwner,
    };
    let path = format!("/v1/projects/{}/content/site", plan.project.uuid());
    let change = Some(address("https://slotwise.example.com/blog/{slug}"));
    for (method, body) in [(Method::GET, None), (Method::PATCH, change)] {
        let (status, answer) = plan.server.send(&stranger, method, &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(answer["message"], "Project was not found.");
    }
}
