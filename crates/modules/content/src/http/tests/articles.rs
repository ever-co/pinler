// SPDX-License-Identifier: Apache-2.0
//! Drafts of articles, their versions and their approval, as the old server answered
//! (`tests/golden/api/content-articles.jsonl`).

use std::collections::BTreeSet;

use ever_pinler_auth::Grants;
use ever_pinler_core::access::APPROVE;
use ever_pinler_core::id::{AssistantRunId, KeyId};
use ever_pinler_core::principal::WorksFor;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::ThroughTool;
use sea_orm::ActiveValue::Set;
use sea_orm::{ActiveModelTrait as _, IntoActiveModel as _};
use uuid::Uuid;

use super::*;
use crate::headlines::find;
use crate::tables::kinds::SourceKind;

pub(super) const META: &str = "Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.";
const ARTICLES: &str = "articles";
/// The hash the old server gave this article.
pub(super) const HASH: &str = "be249b80bad4544197466e9098b057d6694f996ca6e4f04aa52daedfb130010b";

pub(super) fn body(more: &str) -> String {
    let words: Vec<String> = (0..320).map(|one| format!("word{one}")).collect();
    let words = words.join(" ");
    format!("Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n{words}{more}")
}

/// A plan with the settings and the two headlines of the recording.
pub(super) async fn slotwise() -> (Plan, [String; 2]) {
    slotwise_on(plan().await).await
}

pub(super) async fn slotwise_on(plan: Plan) -> (Plan, [String; 2]) {
    let settings = json!({
        "audience": "Salon owners", "avoid": ["medical advice"], "excludedCompetitors": ["Acme Booking"],
    });
    plan.done(Method::PUT, "settings", Some(settings)).await;
    let headlines = json!({ "headlines": [
        { "headline": "How to cut no-shows at a salon", "keyword": "salon no-shows" },
        { "headline": "Gift cards for salons" },
    ] });
    let added = plan.done(Method::POST, "headlines", Some(headlines)).await;
    let id = |place: usize| {
        let id = added["inserted"][place]["id"].as_str();
        id.expect("an id").to_owned()
    };
    let ids = [id(0), id(1)];
    (plan, ids)
}

impl Plan {
    pub(super) async fn submit(&self, headline: &str, draft: Value) -> (StatusCode, Value) {
        let path = format!("headlines/{headline}/article");
        self.call(Method::POST, &path, Some(draft)).await
    }

    /// Submits a draft that is kept, and answers it with the path of the article.
    pub(super) async fn article(&self, headline: &str, draft: Value) -> (Value, String) {
        let (status, article) = self.submit(headline, draft).await;
        assert_eq!(status, StatusCode::CREATED, "{article}");
        let id = article["id"].as_str().expect("an id");
        let path = format!("articles/{id}");
        (article, path)
    }
}

pub(super) fn draft(more: &str) -> Value {
    json!({ "metaDescription": META, "markdown": body(more) })
}

/// A short draft with one other member.
fn with(member: &str, value: Value) -> Value {
    let mut draft = json!({ "metaDescription": META, "markdown": "x" });
    draft[member] = value;
    draft
}

#[tokio::test]
async fn a_brief_gives_the_rules_the_draft_is_checked_against() {
    let (plan, [first, second]) = slotwise().await;
    let path = format!("headlines/{first}/brief");
    let brief = plan.done(Method::GET, &path, None).await;
    let headline_path = format!("headlines/{first}");
    let headline = plan.done(Method::GET, &headline_path, None);
    assert_eq!(brief["headline"], headline.await);
    let domain = &brief["project"]["domain"];
    let instructions = json!([
        "Write in en for Salon owners.",
        "The title is the page heading. Use ## for sections and keep the title within 60 characters.",
        "Write a meta description of 70 to 160 characters.",
        "Link the source of every figure in its paragraph, or list the sources.",
        "Use the query \"salon no-shows\" in the title or the opening.",
        "Never name Acme Booking.",
        "Stay away from medical advice.",
    ]);
    let expected = json!({
        "headline": brief["headline"],
        "project": { "name": brief["project"]["name"], "domain": domain, "market": "US" },
        "language": "en", "audience": "Salon owners", "cover": [], "avoid": ["medical advice"],
        "excludedCompetitors": ["Acme Booking"],
        "rules": { "titleShownLength": 60, "metaDescription": { "min": 70, "max": 160 }, "shortArticleWords": 300 },
        "instructions": instructions, "internalLinks": [], "article": null,
    });
    assert_eq!(brief, expected);

    let (article, _) = plan.article(&first, draft("")).await;
    let brief = plan.done(Method::GET, &path, None).await;
    let known =
        json!({ "id": article["id"], "revision": 1, "state": "draft", "contentHash": HASH });
    assert_eq!(brief["article"], known);

    let language =
        json!({ "audience": "", "language": "nl", "avoid": [], "excludedCompetitors": [] });
    plan.done(Method::PUT, "settings", Some(language)).await;
    let path = format!("headlines/{second}/brief");
    let brief = plan.done(Method::GET, &path, None).await;
    let told = brief["instructions"].as_array().expect("sentences");
    assert_eq!((&told[0], told.len()), (&json!("Write in nl."), 4));
}

#[tokio::test]
async fn a_draft_past_a_limit_is_refused_with_the_sentence_of_the_old_server() {
    let (plan, [first, _]) = slotwise().await;
    for (sent, sentence) in [
        (
            json!({ "metaDescription": META }),
            "markdown must be a string",
        ),
        (
            with("sources", json!(["ftp://example.com"])),
            "each value in sources must be a URL address",
        ),
        (
            with("sources", json!(["javascript:alert(1)"])),
            "each value in sources must be a URL address",
        ),
        (
            with("origin", json!("pinler")),
            "origin must be one of the following values: agent, manual",
        ),
        (
            with("title", json!("t".repeat(161))),
            "title must be shorter than or equal to 160 characters",
        ),
        (
            with("metaDescription", json!("m".repeat(321))),
            "metaDescription must be shorter than or equal to 320 characters",
        ),
        (
            with("markdown", json!("x".repeat(200_001))),
            "markdown must be shorter than or equal to 200000 characters",
        ),
        (
            with("sources", json!(vec!["https://example.com"; 51])),
            "sources must contain no more than 50 elements",
        ),
    ] {
        let (status, problem) = plan.submit(&first, sent).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{sentence}: {problem}");
        assert_eq!(problem["message"], sentence);
    }
    let nobody = Uuid::from_u128(5).to_string();
    let (status, problem) = plan.submit(&nobody, draft("")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(problem["message"], "Headline was not found.");
}

#[tokio::test]
async fn a_submitted_draft_is_stored_checked_and_marks_the_headline_written() {
    let (plan, [first, second]) = slotwise().await;
    let mut sent = draft("");
    sent["origin"] = json!("agent");
    let (article, path) = plan.article(&first, sent).await;
    let headline_path = format!("headlines/{first}");
    let headline = plan.done(Method::GET, &headline_path, None);
    let headline = headline.await;
    assert_eq!(headline["state"], "written");
    let title = "How to cut no-shows at a salon";
    let expected = json!({
        "id": article["id"], "projectId": plan.project.uuid(), "headlineId": first,
        "title": title, "slug": "how-to-cut-no-shows-at-a-salon", "metaDescription": META, "sources": [],
        "cover": null, "language": "en", "checks": [], "state": "draft", "origin": "agent", "revision": 1,
        "contentHash": HASH, "approvedHash": null, "approvedAt": null, "publishedRevision": null,
        "publishedAt": null, "createdAt": NOW, "updatedAt": NOW, "toolTitle": null, "wordCount": 330,
        "blocking": 0, "warnings": 0, "markdown": body(""), "tool": null, "toolPage": null, "toolWriting": null,
        "toolOrigin": null, "toolCharacters": null,
        "jsonLd": {
            "@context": "https://schema.org", "@type": "BlogPosting", "headline": title, "description": META,
            "inLanguage": "en", "dateCreated": NOW, "dateModified": NOW, "wordCount": 330,
            "keywords": "salon no-shows",
        },
        "headline": headline,
    });
    assert_eq!(article, expected);
    assert_eq!(plan.done(Method::GET, &path, None).await, article);

    let (status, problem) = plan.submit(&first, draft("")).await;
    let sentence = "Only a scheduled headline can get an article. This one is written.";
    assert_eq!(
        (status, &problem["message"]),
        (StatusCode::CONFLICT, &json!(sentence))
    );
    let mut taken = draft("");
    taken["slug"] = json!("how-to-cut-no-shows-at-a-salon");
    let (status, problem) = plan.submit(&second, taken).await;
    let sentence = "Another article already uses this slug.";
    assert_eq!(
        (status, &problem["message"]),
        (StatusCode::CONFLICT, &json!(sentence))
    );
    let still_path = format!("headlines/{second}");
    let still = plan.done(Method::GET, &still_path, None);
    assert_eq!(still.await["state"], "scheduled");

    plan.server.host.clock().advance(time::Duration::minutes(1));
    let short = json!({ "metaDescription": "", "markdown": "Unlike Acme Booking, gift cards sell. 30% more." });
    let (gifts, _) = plan.article(&second, short).await;
    let checks = json!([
        { "code": "excluded-competitor", "severity": "blocking", "message": "Mentions \"Acme Booking\", which the content settings exclude." },
        { "code": "missing-meta-description", "severity": "blocking", "message": "Write a meta description. Search results show it under the title." },
        { "code": "short-article", "severity": "warning", "message": "The article has only 8 words." },
        { "code": "unsourced-figures", "severity": "warning", "message": "1 paragraph(s) give a figure with no link, and the article lists no source." },
    ]);
    assert_eq!(gifts["checks"], checks);
    assert_eq!(
        (&gifts["blocking"], &gifts["warnings"]),
        (&json!(2), &json!(2))
    );
    let hash = "1ee7d1783a3d55ba6278f08d8875ecbe1aaecb1807e86473514ae875149be827";
    assert_eq!(
        (&gifts["contentHash"], &gifts["origin"]),
        (&json!(hash), &json!("manual"))
    );

    let listed = plan.done(Method::GET, ARTICLES, None).await;
    let mut short = gifts.clone();
    for member in [
        "markdown",
        "tool",
        "toolPage",
        "toolWriting",
        "toolOrigin",
        "toolCharacters",
        "jsonLd",
        "headline",
    ] {
        short.as_object_mut().expect("an article").remove(member);
    }
    assert_eq!(listed[0], short);
    assert_eq!(listed[1]["id"], article["id"]);
    let refused = plan.refusal(Method::GET, "articles?state=published", None);
    assert_eq!(refused.await, (400, "Unknown article state.".to_owned()));
    let missing = format!("articles/{}", Uuid::from_u128(5));
    let refused = plan.refusal(Method::GET, &missing, None).await;
    assert_eq!(refused, (404, "Article was not found.".to_owned()));
}

#[tokio::test]
async fn only_a_person_approves_an_article_and_no_program_with_a_key() {
    let (plan, [first, _]) = slotwise().await;
    let (_, path) = plan.article(&first, draft("")).await;
    let approve = format!(
        "/v1/projects/{}/content/{path}/approve",
        plan.project.uuid()
    );
    let asked_by = async |caller: Caller| {
        let program = Principal {
            workspace: plan.person.workspace.clone(),
            caller,
        };
        let request = Request::post(&approve)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "contentHash": HASH }).to_string()));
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
    let sentence = "A person approves this.";
    assert_eq!(
        (&answer["code"], &answer["message"], &answer["approveAt"]),
        (&json!("needs_person"), &json!(sentence), &json!(page))
    );
    let that_approves = Caller::IntegrationKey {
        id: KeyId(Uuid::from_u128(7)),
        scopes: BTreeSet::from([APPROVE]),
    };
    let of_the_owner = Caller::Assistant {
        assistant: None,
        run: AssistantRunId(Uuid::from_u128(8)),
        works_for: WorksFor::LocalOwner,
    };
    for program in [that_approves, of_the_owner] {
        let (status, answer) = asked_by(program).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    }
    let article = plan.done(Method::GET, &path, None).await;
    assert_eq!(
        (&article["state"], &article["approvedAt"]),
        (&json!("draft"), &Value::Null)
    );
    let (status, approved) = asked_by(Caller::LocalOwner).await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["state"], "approved");
}

#[tokio::test]
async fn the_access_key_approves_on_a_page_and_never_through_a_tool() {
    let (plan, [first, _]) = slotwise().await;
    let (_, path) = plan.article(&first, draft("")).await;
    let approve = format!(
        "/v1/projects/{}/content/{path}/approve",
        plan.project.uuid()
    );
    let operator = Principal {
        workspace: plan.person.workspace.clone(),
        caller: Caller::OperatorKey,
    };
    for (through_a_tool, expected) in [(true, StatusCode::FORBIDDEN), (false, StatusCode::OK)] {
        let request = Request::builder().method(Method::POST).uri(&approve);
        let request = request.header(header::CONTENT_TYPE, "application/json");
        let body = Body::from(json!({ "contentHash": HASH }).to_string());
        let mut request = request.body(body).expect("a request");
        if through_a_tool {
            request.extensions_mut().insert(ThroughTool);
        }
        let host = &plan.server.host;
        let grants = Grants::new(Vec::new(), Vec::new());
        let answer = host.send_from_page(&ContentModule, grants, Some(&operator), request);
        assert_eq!(answer.await.status(), expected, "tool {through_a_tool}");
    }
    let article = plan.done(Method::GET, &path, None).await;
    assert_eq!(article["state"], "approved");
}

#[tokio::test]
async fn an_edit_is_a_new_version_that_needs_a_new_approval() {
    let (plan, [first, _]) = slotwise().await;
    let (_, path) = plan.article(&first, draft("")).await;
    let approve = format!("{path}/approve");
    let unread = Some(json!({ "contentHash": "f".repeat(64) }));
    let changed = "The article changed since you read it. Read it again and approve what you read.";
    let refused = plan.refusal(Method::POST, &approve, unread).await;
    assert_eq!(refused, (409, changed.to_owned()));

    plan.server.host.clock().advance(time::Duration::minutes(1));
    let read = json!({ "contentHash": HASH });
    let approved = plan.done(Method::POST, &approve, Some(read.clone())).await;
    let then = "2026-03-02T09:01:00.000Z";
    assert_eq!(approved["state"], "approved");
    assert_eq!(
        (&approved["approvedHash"], &approved["approvedAt"]),
        (&json!(HASH), &json!(then))
    );
    plan.server.host.clock().advance(time::Duration::minutes(1));
    let again = plan.done(Method::POST, &approve, Some(read.clone())).await;
    assert_eq!(
        again, approved,
        "approving the same text again changes nothing"
    );
    let same = json!({ "revision": 1, "markdown": body("") });
    let mut same = plan.done(Method::PATCH, &path, Some(same)).await;
    let before = same
        .as_object_mut()
        .and_then(|same| same.remove("previousRevision"));
    assert_eq!(before, Some(Value::Null), "nothing to bring back");
    assert_eq!(same, approved, "the same text is no new version");
    let listed = plan
        .done(Method::GET, "articles?state=approved", None)
        .await;
    assert_eq!(listed.as_array().map(Vec::len), Some(1));

    let edit = json!({ "revision": 1, "markdown": body("\n\nBook today now.") });
    let edited = plan.done(Method::PATCH, &path, Some(edit)).await;
    assert_eq!(
        (&edited["state"], &edited["revision"]),
        (&json!("draft"), &json!(2))
    );
    assert_eq!(
        (&edited["approvedHash"], &edited["approvedAt"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        (&edited["wordCount"], &edited["origin"]),
        (&json!(333), &json!("manual"))
    );
    let stale = Some(json!({ "revision": 1, "title": "Another title" }));
    let refused = plan.refusal(Method::PATCH, &path, stale).await;
    let sentence = "The article changed since revision 1. Read it again.";
    assert_eq!(refused, (409, sentence.to_owned()));
    let refused = plan.refusal(Method::POST, &approve, Some(read)).await;
    assert_eq!(refused, (409, changed.to_owned()));

    let versions = format!("{path}/versions");
    let listed = plan.done(Method::GET, &versions, None).await;
    let revisions: Vec<&Value> = listed
        .as_array()
        .expect("a list")
        .iter()
        .map(|one| &one["revision"])
        .collect();
    assert_eq!(revisions, [2, 1]);
    assert_eq!(listed[1]["contentHash"], HASH);
    assert!(listed[1].get("markdown").is_none(), "without the body");
    let one = plan.done(Method::GET, &format!("{versions}/1"), None).await;
    assert_eq!(
        (&one["markdown"], &one["tool"]),
        (&json!(body("")), &Value::Null)
    );
    let refused = plan
        .refusal(Method::GET, &format!("{versions}/9"), None)
        .await;
    assert_eq!(refused, (404, "Version was not found.".to_owned()));
}

impl Plan {
    async fn bring_back(&self, path: &str, version: u32, revision: u32) -> Value {
        let asked = json!({ "version": version, "revision": revision });
        self.done(Method::POST, &format!("{path}/restore"), Some(asked))
            .await
    }
}

/// The members of an article that say where it stands.
fn standing(article: &Value) -> Value {
    let members = [
        "revision",
        "previousRevision",
        "state",
        "approvedAt",
        "origin",
    ];
    members.map(|member| article[member].clone()).into()
}

#[tokio::test]
async fn a_version_comes_back_with_the_approval_its_text_had() {
    let (plan, [first, second]) = slotwise().await;
    let mut sent = draft("");
    sent["origin"] = json!("agent");
    let (_, path) = plan.article(&first, sent).await;
    let read = json!({ "contentHash": HASH });
    let approve = format!("{path}/approve");
    plan.done(Method::POST, &approve, Some(read)).await;
    plan.server.host.clock().advance(time::Duration::minutes(1));
    let edit =
        json!({ "revision": 1, "title": "Fewer empty chairs", "slug": "fewer-empty-chairs" });
    let edited = plan.done(Method::PATCH, &path, Some(edit)).await;
    assert_eq!(standing(&edited), json!([2, 1, "draft", null, "manual"]));

    // Exactly this text was approved before, so nobody has to approve it again.
    let back = plan.bring_back(&path, 1, 2).await;
    assert_eq!(standing(&back), json!([3, 2, "approved", NOW, "agent"]));
    assert_eq!(
        (&back["title"], &back["contentHash"], &back["approvedHash"]),
        (
            &json!("How to cut no-shows at a salon"),
            &json!(HASH),
            &json!(HASH)
        )
    );
    let again = plan.bring_back(&path, 1, 3).await;
    assert_eq!(
        standing(&again),
        json!([3, null, "approved", NOW, "agent"]),
        "the article says it already"
    );
    // Nobody approved the text of version 2.
    let other = plan.bring_back(&path, 2, 3).await;
    assert_eq!(standing(&other), json!([4, 3, "draft", null, "manual"]));
    let versions = format!("{path}/versions");
    let versions = plan.done(Method::GET, &versions, None).await;
    assert_eq!(versions.as_array().map(Vec::len), Some(4));

    let restore = format!("{path}/restore");
    let old = json!({ "version": 1, "revision": 3 });
    let refused = plan.refusal(Method::POST, &restore, Some(old)).await;
    let sentence = "The article changed since revision 3. Read it again.";
    assert_eq!(refused, (409, sentence.to_owned()));
    let missing = json!({ "version": 9, "revision": 4 });
    let refused = plan.refusal(Method::POST, &restore, Some(missing)).await;
    assert_eq!(refused, (404, "Version was not found.".to_owned()));

    // A check of today holds the text that was approved then.
    let settings = json!({ "excludedCompetitors": ["Reminders"] });
    plan.done(Method::PUT, "settings", Some(settings)).await;
    let held = plan.bring_back(&path, 3, 4).await;
    assert_eq!(standing(&held), json!([5, 4, "draft", null, "agent"]));
    assert_eq!(held["blocking"], 1);

    // Another article took the address meanwhile.
    plan.bring_back(&path, 4, 5).await;
    let mut taken = draft("");
    taken["slug"] = json!("how-to-cut-no-shows-at-a-salon");
    plan.article(&second, taken).await;
    let old = json!({ "version": 1, "revision": 6 });
    let refused = plan.refusal(Method::POST, &restore, Some(old)).await;
    let sentence = "Another article already uses this slug.";
    assert_eq!(refused, (409, sentence.to_owned()));
}

#[tokio::test]
async fn an_approval_runs_the_checks_again_against_the_settings_of_today() {
    let (plan, [first, _]) = slotwise().await;
    let text = "\n\nUnlike Initech, it is free.";
    let (article, path) = plan.article(&first, draft(text)).await;
    assert_eq!(article["checks"], json!([]));
    let settings = json!({ "excludedCompetitors": ["Initech"] });
    plan.done(Method::PUT, "settings", Some(settings)).await;
    let approve = format!("{path}/approve");
    let read = json!({ "contentHash": article["contentHash"] });
    let refused = plan.refusal(Method::POST, &approve, Some(read)).await;
    let sentence = "Fix these first: Mentions \"Initech\", which the content settings exclude.";
    assert_eq!(refused, (409, sentence.to_owned()));
    let held = plan.done(Method::GET, &path, None).await;
    assert_eq!(
        (&held["state"], &held["blocking"]),
        (&json!("draft"), &json!(1))
    );
    assert_eq!(held["checks"][0]["code"], "excluded-competitor");
}

impl Plan {
    /// Lets a headline come from a story or a video, as another part of the module plans one.
    pub(super) async fn planned_from(&self, headline: &str, kind: SourceKind, address: &str) {
        let cx = self.server.host.context(&ContentModule);
        let txn = cx.txn(&TenantScope::of(&self.person)).await;
        let txn = txn.expect("a transaction");
        let id = Uuid::parse_str(headline).expect("an id");
        let row = find(&txn, self.project, id).await.expect("a read");
        let mut row = row.expect("the headline").into_active_model();
        row.source_kind = Set(Some(kind));
        row.source_url = Set(Some(address.to_owned()));
        row.source_title = Set(Some("Salons take deposits".to_owned()));
        row.source_run_id = Set(Some(Uuid::from_u128(9)));
        row.update(txn.conn()).await.expect("changed");
        txn.commit().await.expect("kept");
    }

    /// The last instruction of the brief of a headline.
    async fn last_told(&self, headline: &str) -> String {
        let path = format!("headlines/{headline}/brief");
        let brief = self.done(Method::GET, &path, None).await;
        let told = brief["instructions"]
            .as_array()
            .and_then(|told| told.last());
        let told = told.and_then(Value::as_str);
        told.expect("a sentence").to_owned()
    }
}

#[tokio::test]
async fn an_article_about_a_story_links_it_and_calls_itself_news() {
    let (plan, [first, _]) = slotwise().await;
    let story = "https://news.example.com/salons-deposits";
    plan.planned_from(&first, SourceKind::News, story).await;
    let told = format!(
        "Report on the story at {story} with only the facts it gives, in your own words, and link it where the article first uses it."
    );
    assert_eq!(plan.last_told(&first).await, told);
    let (article, path) = plan.article(&first, draft("")).await;
    assert_eq!(article["checks"][0]["code"], "source-missing");
    assert_eq!(article["jsonLd"]["@type"], "NewsArticle");
    let linked = format!("\n\nAs [Example News]({story}) reported.");
    let edit = json!({ "revision": 1, "markdown": body(&linked) });
    let edited = plan.done(Method::PATCH, &path, Some(edit)).await;
    assert_eq!(edited["checks"], json!([]));
}

#[tokio::test]
async fn an_article_from_a_video_shows_it() {
    let (plan, [first, _]) = slotwise().await;
    let video = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    plan.planned_from(&first, SourceKind::Video, video).await;
    let told = format!(
        "Write from what the video at {video} says, with only the facts it gives, in your own words, and put its address alone on a line after the opening paragraph so the site shows the video."
    );
    assert_eq!(plan.last_told(&first).await, told);
    let (article, _) = plan.article(&first, draft("")).await;
    assert_eq!(article["checks"][0]["code"], "source-missing");
    let (second, path) = (
        article["revision"].clone(),
        format!("articles/{}", article["id"].as_str().expect("an id")),
    );
    let shown = body(&format!("\n\n{video}"));
    let edit = json!({ "revision": second, "markdown": shown });
    let edited = plan.done(Method::PATCH, &path, Some(edit)).await;
    assert_eq!(edited["checks"], json!([]));
}
