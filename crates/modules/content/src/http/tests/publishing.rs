// SPDX-License-Identifier: Apache-2.0
//! Publishing, and what the site of a project reads, as the old server answered
//! (`tests/golden/api/content-publishing.jsonl`).

use std::collections::BTreeSet;

use ever_pinler_core::access::APPROVE;
use ever_pinler_core::id::KeyId;
use ever_pinler_workspaces_api::KeyScope;
use time::Duration;
use uuid::Uuid;

use super::articles::{HASH, META, body, draft, slotwise};
use super::*;
use crate::tables::kinds::SourceKind;

const PUBLISHED: &str = "published";
const FIRST_SLUG: &str = "how-to-cut-no-shows-at-a-salon";

impl Plan {
    fn a_minute_later(&self) {
        self.server.host.clock().advance(Duration::minutes(1));
    }

    /// Approves an article as it stands, and answers its hash.
    pub(super) async fn approved(&self, path: &str) -> String {
        let article = self.done(Method::GET, path, None).await;
        let hash = article["contentHash"].as_str().expect("a hash").to_owned();
        let read = json!({ "contentHash": hash });
        self.done(Method::POST, &format!("{path}/approve"), Some(read))
            .await;
        hash
    }

    /// Approves an article as it stands and publishes it.
    async fn publish(&self, path: &str) -> Value {
        let read = json!({ "contentHash": self.approved(path).await });
        self.done(Method::POST, &format!("{path}/publish"), Some(read))
            .await
    }

    /// The types of the events that were sent, with the data of each.
    fn told(&self) -> Vec<(String, Value)> {
        let events = self.server.host.events().into_iter();
        events
            .map(|event| (event.event_type.to_string(), event.data))
            .collect()
    }
}

#[tokio::test]
async fn a_site_reads_only_the_version_that_was_approved_and_published() {
    let (plan, [first, _]) = slotwise().await;
    let (article, path) = plan.article(&first, draft("")).await;
    let publish = format!("{path}/publish");
    let read = json!({ "contentHash": HASH });
    let refused = plan
        .refusal(Method::POST, &publish, Some(read.clone()))
        .await;
    let unapproved = "Approve this version before publishing it.";
    assert_eq!(refused, (409, unapproved.to_owned()));
    let unread = Some(json!({ "contentHash": "f".repeat(64) }));
    let refused = plan.refusal(Method::POST, &publish, unread).await;
    let changed = "The article changed since you read it. Read it again and publish what you read.";
    assert_eq!(refused, (409, changed.to_owned()));
    assert_eq!(plan.told().len(), 0);

    plan.approved(&path).await;
    plan.a_minute_later();
    let live = plan.done(Method::POST, &publish, Some(read.clone())).await;
    let then = "2026-03-02T09:01:00.000Z";
    assert_eq!(
        (&live["publishedRevision"], &live["publishedAt"]),
        (&json!(1), &json!(then))
    );
    plan.a_minute_later();
    let again = plan.done(Method::POST, &publish, Some(read)).await;
    assert_eq!(again, live, "publishing the live version changes nothing");

    let summary = json!({
        "id": article["id"], "kind": "article", "slug": FIRST_SLUG, "url": null,
        "title": "How to cut no-shows at a salon", "metaDescription": META, "language": "en", "revision": 1,
        "sources": [], "cover": null, "toolTitle": null, "wordCount": 330, "publishedAt": then, "updatedAt": NOW,
    });
    let listed = plan.done(Method::GET, PUBLISHED, None).await;
    assert_eq!(listed, json!([summary]));
    let one = format!("{PUBLISHED}/{FIRST_SLUG}");
    let page = plan.done(Method::GET, &one, None).await;
    let mut whole = summary.clone();
    let paragraph = body("").split("\n\n").last().unwrap_or_default().to_owned();
    whole["markdown"] = json!(body(""));
    whole["tool"] = Value::Null;
    whole["html"] = json!(format!(
        "<p>Salon no-shows cost a chair a full slot.</p>\n<h2>Reminders</h2>\n<p>{paragraph}</p>"
    ));
    whole["jsonLd"] = json!({
        "@context": "https://schema.org", "@type": "BlogPosting", "headline": "How to cut no-shows at a salon",
        "description": META, "inLanguage": "en", "dateCreated": NOW, "dateModified": NOW, "wordCount": 330,
        "datePublished": then, "keywords": "salon no-shows",
    });
    assert_eq!(page, whole);
}

#[tokio::test]
async fn a_newer_draft_waits_until_it_is_approved_and_published_too() {
    let (plan, [first, _]) = slotwise().await;
    let (_, path) = plan.article(&first, draft("")).await;
    plan.publish(&path).await;
    let one = format!("{PUBLISHED}/{FIRST_SLUG}");
    let before = plan.done(Method::GET, &one, None).await;

    plan.a_minute_later();
    let edit =
        json!({ "revision": 1, "slug": "salon-no-shows", "markdown": body("\n\nOne more line.") });
    let edited = plan.done(Method::PATCH, &path, Some(edit)).await;
    assert_eq!(edited["publishedRevision"], 1);
    assert_eq!(plan.done(Method::GET, &one, None).await, before);
    let absent = (404, "No published article uses this slug.".to_owned());
    let renamed = format!("{PUBLISHED}/salon-no-shows");
    assert_eq!(plan.refusal(Method::GET, &renamed, None).await, absent);
    let draft = Some(json!({ "contentHash": edited["contentHash"] }));
    let refused = plan
        .refusal(Method::POST, &format!("{path}/publish"), draft)
        .await;
    assert_eq!(
        refused,
        (409, "Approve this version before publishing it.".to_owned())
    );

    plan.a_minute_later();
    plan.publish(&path).await;
    assert_eq!(plan.refusal(Method::GET, &one, None).await, absent);
    let page = plan.done(Method::GET, &renamed, None).await;
    assert_eq!(
        (&page["revision"], &page["wordCount"]),
        (&json!(2), &json!(333))
    );
    assert_eq!(
        page["updatedAt"], "2026-03-02T09:01:00.000Z",
        "when it was written"
    );
    assert_eq!(page["publishedAt"], "2026-03-02T09:02:00.000Z");
}

#[tokio::test]
async fn taking_an_article_down_keeps_it_and_tells_what_went() {
    let (plan, [first, _]) = slotwise().await;
    let site = json!({ "articleAddress": "https://slotwise.example.com/blog/{slug}" });
    plan.done(Method::PATCH, "site", Some(site)).await;
    let (article, path) = plan.article(&first, draft("")).await;
    let unpublish = format!("{path}/unpublish");
    let never = plan.done(Method::POST, &unpublish, None).await;
    assert_eq!(never["publishedRevision"], Value::Null);
    assert!(plan.told().is_empty(), "nothing was live");
    plan.publish(&path).await;
    let renamed = json!({ "revision": 1, "slug": "salon-no-shows" });
    plan.done(Method::PATCH, &path, Some(renamed)).await;

    plan.a_minute_later();
    let down = plan.done(Method::POST, &unpublish, None).await;
    assert_eq!(
        (&down["publishedRevision"], &down["publishedAt"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(down["revision"], 2, "the article stays");
    let again = plan.done(Method::POST, &unpublish, None).await;
    assert_eq!(again, down);
    assert_eq!(plan.done(Method::GET, PUBLISHED, None).await, json!([]));

    let of = |at: &str| {
        json!({
            "projectId": plan.project.uuid(), "articleId": article["id"], "revision": 1, "slug": FIRST_SLUG,
            "url": format!("https://slotwise.example.com/blog/{FIRST_SLUG}"), "at": at,
        })
    };
    let expected = [
        (
            "content.article.published.v1".to_owned(),
            of("2026-03-02T09:00:00Z"),
        ),
        (
            "content.article.unpublished.v1".to_owned(),
            of("2026-03-02T09:01:00Z"),
        ),
    ];
    assert_eq!(plan.told(), expected);
    let entries = plan.server.host.audit();
    let entries: Vec<_> = entries
        .iter()
        .map(|entry| {
            (
                entry.entry_type.as_str(),
                entry.record.map(|id| id.to_string()),
            )
        })
        .collect();
    let id = article["id"].as_str().map(str::to_owned);
    let expected = [
        ("content.article.published", id.clone()),
        ("content.article.taken-down", id),
    ];
    assert_eq!(entries, expected);
}

#[tokio::test]
async fn only_a_person_publishes_and_no_program_with_a_key() {
    let (plan, [first, _]) = slotwise().await;
    let (_, path) = plan.article(&first, draft("")).await;
    let hash = plan.approved(&path).await;
    let publish = format!(
        "/v1/projects/{}/content/{path}/publish",
        plan.project.uuid()
    );
    let asked_by = async |caller: Caller| {
        let program = Principal {
            workspace: plan.person.workspace.clone(),
            caller,
        };
        let request = Request::post(&publish)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "contentHash": hash }).to_string()));
        let request = request.expect("a request");
        let host = &plan.server.host;
        let answer = host.send_guarded(&ContentModule, Grants::default(), Some(&program), request);
        let answer = answer.await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 4_000_000).await;
        let answer: Value = serde_json::from_slice(&body.expect("a body")).expect("json");
        (status, answer)
    };
    let (status, answer) = asked_by(Caller::OperatorKey).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    let page = format!("/projects/{}/content", plan.project.uuid());
    assert_eq!(
        (&answer["code"], &answer["approveAt"]),
        (&json!("needs_person"), &json!(page))
    );
    let that_approves = Caller::IntegrationKey {
        id: KeyId(Uuid::from_u128(7)),
        scopes: BTreeSet::from([APPROVE]),
    };
    let (status, answer) = asked_by(that_approves).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(plan.done(Method::GET, PUBLISHED, None).await, json!([]));
    assert_eq!(plan.told().len(), 0);
}

/// No site could show it, so a person reads why before anything goes out.
#[tokio::test]
async fn an_article_with_too_much_in_one_line_is_not_published() {
    let (plan, [first, _]) = slotwise().await;
    let line = "**bold** and `code` ".repeat(9_000);
    let (_, path) = plan.article(&first, draft(&format!("\n\n{line}"))).await;
    let hash = plan.approved(&path).await;
    let read = Some(json!({ "contentHash": hash }));
    let publish = format!("{path}/publish");
    let refused = plan.refusal(Method::POST, &publish, read).await;
    let sentence = "Line 7 is too long for the formatting in it. Break it into shorter paragraphs with an empty line between them.";
    assert_eq!(refused, (400, sentence.to_owned()));
    assert_eq!(plan.done(Method::GET, PUBLISHED, None).await, json!([]));
    assert_eq!(plan.told().len(), 0);
}

#[tokio::test]
async fn two_clicks_at_once_publish_once() {
    let (plan, [first, _]) = slotwise().await;
    let (_, path) = plan.article(&first, draft("")).await;
    let read = Some(json!({ "contentHash": plan.approved(&path).await }));
    let publish = format!("{path}/publish");
    let (one, other) = tokio::join!(
        plan.call(Method::POST, &publish, read.clone()),
        plan.call(Method::POST, &publish, read.clone()),
    );
    let statuses = [one.0, other.0];
    assert!(statuses.contains(&StatusCode::OK), "{statuses:?}");
    for (status, answer) in [one, other] {
        let sentence = "The article changed meanwhile. Read it again.";
        let is_fine = status == StatusCode::OK || answer["message"] == sentence;
        assert!(is_fine, "{status} {answer}");
    }
    assert_eq!(plan.told().len(), 1);
}

#[tokio::test]
async fn a_site_reads_the_article_as_html_with_the_nofollow_choice_applied() {
    let (plan, [first, _]) = slotwise().await;
    let links = "\n\nSee [pricing](https://slotwise.example.com/pricing) and [the study](https://research.example/no-shows).";
    let (_, path) = plan.article(&first, draft(links)).await;
    plan.publish(&path).await;
    let one = format!("{PUBLISHED}/{FIRST_SLUG}");
    let page = plan.done(Method::GET, &one, None).await;
    let last = |marked: &str| {
        format!(
            "<p>See <a href=\"https://slotwise.example.com/pricing\">pricing</a> and <a href=\"https://research.example/no-shows\"{marked}>the study</a>.</p>"
        )
    };
    let html = page["html"].as_str().unwrap_or_default();
    assert!(html.ends_with(&last("")), "{html}");
    let choice = json!({ "nofollowExternalLinks": true });
    plan.done(Method::PUT, "settings", Some(choice)).await;
    let page = plan.done(Method::GET, &one, None).await;
    let html = page["html"].as_str().unwrap_or_default();
    assert!(html.ends_with(&last(" rel=\"nofollow\"")), "{html}");
}

#[tokio::test]
async fn published_articles_carry_their_address_once_the_project_has_one() {
    let (plan, [first, _]) = slotwise().await;
    let (_, path) = plan.article(&first, draft("")).await;
    plan.publish(&path).await;
    let site = json!({ "articleAddress": "https://slotwise.example.com/blog/{slug}" });
    plan.done(Method::PATCH, "site", Some(site)).await;
    let url = format!("https://slotwise.example.com/blog/{FIRST_SLUG}");
    let listed = plan.done(Method::GET, PUBLISHED, None).await;
    assert_eq!(listed[0]["url"], url);
    let page = plan
        .done(Method::GET, &format!("{PUBLISHED}/{FIRST_SLUG}"), None)
        .await;
    assert_eq!(page["url"], url);
    let data = &page["jsonLd"];
    assert_eq!(
        (&data["url"], &data["mainEntityOfPage"]),
        (&json!(url), &json!(url))
    );
}

#[tokio::test]
async fn a_site_asks_for_one_kind_of_article() {
    let (plan, [first, second]) = slotwise().await;
    let story = "https://news.example.com/salons-deposits";
    plan.planned_from(&first, SourceKind::News, story).await;
    let linked = draft(&format!("\n\nAs [Example News]({story}) reported."));
    for (headline, text) in [(&first, linked), (&second, draft(""))] {
        let (_, path) = plan.article(headline, text).await;
        plan.publish(&path).await;
        plan.a_minute_later();
    }
    for (query, kinds) in [
        ("", vec!["article", "news"]),
        ("?kind=news", vec!["news"]),
        ("?kind=article", vec!["article"]),
        ("?kind=video", vec![]),
        ("?limit=1&offset=1", vec!["news"]),
    ] {
        let listed = plan
            .done(Method::GET, &format!("{PUBLISHED}{query}"), None)
            .await;
        let listed = listed.as_array().expect("a list").iter();
        let found: Vec<_> = listed.map(|one| one["kind"].clone()).collect();
        assert_eq!(found, kinds, "{query}");
    }
    let refused = plan
        .refusal(Method::GET, &format!("{PUBLISHED}?kind=podcast"), None)
        .await;
    let sentence = "Use kind=article, kind=news or kind=video.";
    assert_eq!(refused, (400, sentence.to_owned()));
}

#[tokio::test]
async fn keys_with_read_access_reach_only_the_published_content() {
    let (plan, [first, _]) = slotwise().await;
    let (_, path) = plan.article(&first, draft("")).await;
    plan.publish(&path).await;
    let key = Principal {
        workspace: plan.person.workspace.clone(),
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([KeyScope::Read.name()]),
        },
    };
    let grants = || Grants::new(KeyScope::declared(), Vec::new());
    let one = format!("{PUBLISHED}/{FIRST_SLUG}");
    for (method, path, expected) in [
        (Method::GET, PUBLISHED, 200),
        (Method::GET, &one, 200),
        (Method::GET, "articles", 403),
        (Method::GET, "site", 403),
        (Method::POST, &format!("{path}/publish"), 403),
        (Method::POST, &format!("{path}/unpublish"), 403),
    ] {
        let address = format!("/v1/projects/{}/content/{path}", plan.project.uuid());
        let request = Request::builder().method(method.clone()).uri(&address);
        let request = request.header(header::CONTENT_TYPE, "application/json");
        let request = request.body(Body::from("{}")).expect("a request");
        let host = &plan.server.host;
        let answer = host.send_guarded(&ContentModule, grants(), Some(&key), request);
        let status = answer.await.status().as_u16();
        assert_eq!(status, expected, "{method} {path}");
    }
}

#[test]
fn the_demo_reads_the_site_and_changes_nothing_about_it() {
    let sentence =
        "The demo does not publish anywhere. Open your own workspace to connect your site.";
    assert_eq!(demo_refusal("patch", "site"), sentence);
    assert_eq!(demo_refusal("get", "site"), Value::Null);
}
