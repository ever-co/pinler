// SPDX-License-Identifier: Apache-2.0
//! Mini-tools set by a person and written by a made-up model, as the old server answered
//! (`tests/golden/api/content-tools.jsonl`, `tests/golden/api/content-tool-writing.jsonl`).

use axum::http::{HeaderMap, HeaderName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::{Job, JobEnd, JobError};
use ever_pinler_model_api::{ChatReply, ModelError, Stop};
use uuid::Uuid;

use super::articles::{META, body};
use super::writing::{RecordedWriter, WRITER, connected, disconnected};
use super::*;
use crate::articles::{NextVersion, find, save};
use crate::checks::Checks;
use crate::drafts::Draft;
use crate::tables::article;
use crate::tables::kinds::ArticleOrigin;
use crate::tool_attempts::{NewToolAttempt, queue};

const CALCULATOR: &str = "<label>Empty chairs a week <input id=\"c\" type=\"number\" value=\"4\"></label><button type=\"button\" id=\"go\">Work it out</button><p id=\"o\"></p><script>go.onclick = () => { o.textContent = c.value * 60; };</script>";
const ASKED: &str = "A tip calculator for salon bookings";

/// A plan with an article and a connected model.
struct Desk {
    plan: Plan,
    model: RecordedWriter,
    article: String,
}

async fn desk() -> Desk {
    let model = RecordedWriter::default();
    let plan = plan_on(connected(server().await, &model));
    let settings = json!({ "excludedCompetitors": ["Acme Booking"] });
    plan.done(Method::PUT, "settings", Some(settings)).await;
    let ids = plan.add(&["How much to tip at a salon"]).await;
    let draft = json!({ "metaDescription": META, "markdown": body("") });
    let path = format!("headlines/{}/article", ids[0]);
    let (status, article) = plan.call(Method::POST, &path, Some(draft)).await;
    assert_eq!(status, StatusCode::CREATED, "{article}");
    let id = article["id"].as_str().expect("an id");
    let article = format!("articles/{id}");
    Desk {
        plan,
        model,
        article,
    }
}

fn answer(html: &str) -> String {
    json!({ "title": "Salon tip calculator", "html": html, "height": 300 }).to_string()
}

impl Desk {
    async fn set(&self, tool: Value) -> (StatusCode, Value) {
        let path = format!("{}/tool", self.article);
        self.plan.call(Method::PUT, &path, Some(tool)).await
    }

    async fn write(&self, more: Value) -> (StatusCode, Value) {
        self.write_keyed(more, None).await
    }

    /// Asks for a tool with the key of a click.
    async fn write_keyed(&self, more: Value, key: Option<&str>) -> (StatusCode, Value) {
        let mut asked = json!({ "writerId": WRITER, "description": ASKED });
        for (name, value) in more.as_object().into_iter().flatten() {
            asked[name] = value.clone();
        }
        let path = format!("{}/tool/write", self.article);
        self.plan.keyed(&path, asked, key).await
    }

    async fn read(&self) -> Value {
        self.plan.done(Method::GET, &self.article, None).await
    }

    fn job(&self, attempt: &Value) -> Job {
        let id = attempt["id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok());
        let mut jobs = self.plan.server.host.jobs().into_iter();
        jobs.find(|job| job.record == id)
            .expect("the job of the attempt")
    }

    async fn work(&self, attempt: &Value) -> Result<(), JobError> {
        let cx = self.plan.server.host.context(&ContentModule);
        let declared = ContentModule.jobs();
        declared[1].handler.run(&cx, &self.job(attempt)).await
    }

    /// Asks for a tool, lets the model answer with this page and answers how the writing ended.
    async fn written(&self, html: &str) -> Value {
        self.model.answers(answer(html));
        let (status, attempt) = self.write(json!({})).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{attempt}");
        self.work(&attempt).await.expect("the model answered");
        self.read().await
    }
}

fn message((status, answer): (StatusCode, Value)) -> (u16, String) {
    let message = answer["message"].as_str().unwrap_or_default();
    (status.as_u16(), message.to_owned())
}

#[tokio::test]
async fn a_tool_is_set_checked_and_removed_with_the_revision_that_was_read() {
    let desk = desk().await;
    let tool = json!({ "revision": 1, "title": " No-show cost calculator ", "html": CALCULATOR });
    let mut old = tool.clone();
    old["revision"] = json!(2);
    let refused = message(desk.set(old).await);
    let sentence = "The article changed since revision 2. Read it again.";
    assert_eq!(refused, (409, sentence.to_owned()));
    let mut low = tool.clone();
    low["height"] = json!(90);
    let refused = message(desk.set(low).await);
    assert_eq!(
        refused,
        (400, "height must not be less than 120".to_owned())
    );
    let mut long = tool.clone();
    long["html"] = json!("x".repeat(100_001));
    let refused = message(desk.set(long).await);
    let sentence = "Keep the mini-tool between 1 and 100,000 characters.";
    assert_eq!(refused, (400, sentence.to_owned()));

    let (status, set) = desk.set(tool.clone()).await;
    assert_eq!(status, StatusCode::OK, "{set}");
    let kept = json!({ "title": "No-show cost calculator", "html": CALCULATOR, "height": 480 });
    assert_eq!((&set["tool"], &set["revision"]), (&kept, &json!(2)));
    assert_eq!(set["previousRevision"], 1);
    assert_eq!(set["toolTitle"], "No-show cost calculator");
    assert_eq!(
        (&set["toolCharacters"], &set["toolOrigin"]),
        (&json!(CALCULATOR.len()), &json!("manual"))
    );
    let page = set["toolPage"].as_str().expect("its page");
    assert!(page.contains("default-src 'none'"), "{page}");
    let mut same = tool;
    same["revision"] = json!(2);
    let (_, again) = desk.set(same).await;
    assert_eq!(again["revision"], 2, "the same tool is no new version");
    assert_eq!(again["previousRevision"], json!(null));

    let calling = json!({
        "revision": 2, "title": "Rates", "html": "<script>fetch(\"/rates\")</script>", "height": 300, "origin": "agent",
    });
    let (_, calling) = desk.set(calling).await;
    assert_eq!(
        (&calling["blocking"], &calling["origin"]),
        (&json!(1), &json!("agent"))
    );
    let sentence = "The mini-tool calls the network (fetch), which its frame blocks. A tool works only with what the visitor enters.";
    assert_eq!(calling["checks"][0]["message"], sentence);

    let path = format!("{}/tool?revision=3", desk.article);
    let without = desk.plan.done(Method::DELETE, &path, None).await;
    assert_eq!(
        (&without["tool"], &without["revision"]),
        (&json!(null), &json!(4))
    );
    assert_eq!(
        (&without["toolOrigin"], &without["previousRevision"]),
        (&json!(null), &json!(3))
    );
    let path = format!("{}/tool?revision=4", desk.article);
    let without = desk.plan.done(Method::DELETE, &path, None).await;
    assert_eq!(
        without["revision"], 4,
        "an article without a tool stays as it is"
    );
}

#[tokio::test]
async fn an_article_says_who_wrote_its_tool_whoever_changed_the_text_since() {
    let desk = desk().await;
    let origins = |article: &Value| (article["toolOrigin"].clone(), article["origin"].clone());
    let tool = json!({ "revision": 1, "title": "Tips", "html": CALCULATOR, "origin": "agent" });
    let (_, set) = desk.set(tool).await;
    assert_eq!(origins(&set), (json!("agent"), json!("agent")));
    let edit = json!({ "revision": 2, "title": "How much to tip" });
    let edit = desk.plan.done(Method::PATCH, &desk.article, Some(edit));
    let edited = edit.await;
    assert_eq!(origins(&edited), (json!("agent"), json!("manual")));

    let path = format!("{}/tool?revision=3", desk.article);
    let without = desk.plan.done(Method::DELETE, &path, None).await;
    assert_eq!(without["previousRevision"], 3);
    let back = json!({ "version": 3, "revision": 4 });
    let path = format!("{}/restore", desk.article);
    let back = desk.plan.done(Method::POST, &path, Some(back)).await;
    assert_eq!(origins(&back), (json!("agent"), json!("manual")));
    assert_eq!(back["tool"], edited["tool"]);
}

/// What a frame gets that asks for the page of the mini-tool.
struct Shown {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
}

impl Shown {
    fn header(&self, name: HeaderName) -> &str {
        let value = self.headers.get(name);
        value
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }

    fn refusal(&self) -> (u16, String) {
        let answer = serde_json::from_str(&self.text).expect("a refusal");
        message((self.status, answer))
    }
}

impl Desk {
    async fn open(&self, caller: &Principal, revision: u32) -> Shown {
        let project = self.plan.project.uuid();
        let path = format!(
            "/v1/projects/{project}/content/{}/tool/page?revision={revision}",
            self.article
        );
        let request = Request::builder().uri(path).body(Body::empty());
        let request = request.expect("a request");
        let host = &self.plan.server.host;
        let answer = host.send(&ContentModule, Some(caller), request).await;
        let (parts, body) = answer.into_parts();
        let body = to_bytes(body, 4_000_000).await.expect("a body");
        Shown {
            status: parts.status,
            headers: parts.headers,
            text: String::from_utf8(body.to_vec()).expect("a text"),
        }
    }
}

#[tokio::test]
async fn the_preview_of_a_tool_has_an_address_of_its_own_and_runs_cut_off_from_the_site() {
    let desk = desk().await;
    let person = &desk.plan.person;
    let sentence = "The article has no mini-tool to show. One with a check marked to fix runs once it is fixed.";
    let without = desk.open(person, 1).await;
    assert_eq!(without.refusal(), (404, sentence.to_owned()));

    let tool = json!({ "revision": 1, "title": "No-show cost calculator", "html": CALCULATOR });
    let (_, set) = desk.set(tool).await;
    let shown = desk.open(person, 2).await;
    assert_eq!(shown.status, StatusCode::OK, "{}", shown.text);
    assert_eq!(
        set["toolPage"], shown.text,
        "what the published article holds in its frame"
    );
    let policy = shown.header(header::CONTENT_SECURITY_POLICY);
    let rules = [
        "default-src 'none'; script-src 'unsafe-inline'",
        "; sandbox allow-scripts; ",
        "; frame-ancestors 'self'",
    ];
    for rule in rules {
        assert!(policy.contains(rule), "{policy}");
    }
    assert!(!policy.contains("allow-same-origin"), "{policy}");
    assert_eq!(
        shown.header(header::CONTENT_TYPE),
        "text/html; charset=utf-8"
    );
    assert_eq!(shown.header(header::CACHE_CONTROL), "private, no-store");

    // A person tries the version they read, not one somebody saved meanwhile.
    let changed = "The article changed since revision 1. Read it again.";
    let old = desk.open(person, 1).await;
    assert_eq!(old.refusal(), (409, changed.to_owned()));

    let [_, other] = two_workspaces();
    let stranger = Principal {
        workspace: other,
        caller: Caller::LocalOwner,
    };
    let refused = desk.open(&stranger, 2).await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND, "{}", refused.text);

    let html = "<script>fetch(\"/rates\")</script>";
    let calling = json!({ "revision": 2, "title": "Rates", "html": html });
    let (_, calling) = desk.set(calling).await;
    assert_eq!(calling["blocking"], 1);
    let held = desk.open(person, 3).await;
    assert_eq!(held.refusal(), (404, sentence.to_owned()));
}

#[test]
fn the_demo_asks_no_model_for_a_tool() {
    let sentence =
        "The demo does not write with AI. Open your own workspace to use a connected writer.";
    let write = demo_refusal("post", "articles/{articleId}/tool/write");
    assert_eq!(write, sentence);
    let set = demo_refusal("put", "articles/{articleId}/tool");
    assert_eq!(set, Value::Null);
}

#[tokio::test]
async fn pinler_writes_a_tool_into_a_new_version_of_the_article() {
    let desk = desk().await;
    let refused = message(desk.write(json!({ "description": "  " })).await);
    let sentence = "Say what the mini-tool should do in 1 to 300 characters.";
    assert_eq!(refused, (400, sentence.to_owned()));
    let (status, queued) = desk.write(json!({ "height": 640 })).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{queued}");
    assert_eq!(
        (&queued["state"], &queued["revision"]),
        (&json!("queued"), &json!(1))
    );
    let busy = "Pinler is already writing a mini-tool for this article. Read the article to follow it, and ask again once it is done or failed.";
    let again = message(desk.write(json!({})).await);
    assert_eq!(again, (409, busy.to_owned()));

    // Somebody edits the article while the model writes. The tool goes into what the article says now.
    let edit = json!({ "revision": 1, "title": "How much to tip" });
    let edited = desk
        .plan
        .done(Method::PATCH, &desk.article, Some(edit))
        .await;
    assert_eq!(edited["toolWriting"]["state"], "queued");
    desk.model.answers(answer(CALCULATOR));
    desk.work(&queued).await.expect("written");
    desk.work(&queued).await.expect("nothing left to do");
    assert_eq!(desk.model.asked().len(), 1, "one attempt asks once");
    let article = desk.read().await;
    assert_eq!(
        (&article["title"], &article["origin"]),
        (&json!("How much to tip"), &json!("pinler"))
    );
    let kept = json!({ "title": "Salon tip calculator", "html": CALCULATOR, "height": 640 });
    assert_eq!(article["tool"], kept);
    let expected = json!({
        "id": queued["id"], "articleId": article["id"], "writerId": WRITER, "description": ASKED, "height": 640,
        "revision": 1, "state": "done", "error": null, "checks": [], "savedRevision": 3, "model": "test-model",
        "inputTokens": 900, "outputTokens": 1400, "requestedAt": NOW, "startedAt": NOW, "finishedAt": NOW,
    });
    assert_eq!(article["toolWriting"], expected);
}

#[tokio::test]
async fn a_written_tool_that_would_hold_the_approval_is_not_kept() {
    let desk = desk().await;
    let calling = "<script>fetch(\"/rates\")</script>";
    let article = desk.written(calling).await;
    let writing = &article["toolWriting"];
    let sentence = "The mini-tool the model wrote was not saved. The mini-tool calls the network (fetch), which its frame blocks. A tool works only with what the visitor enters. Ask again.";
    assert_eq!(
        (&writing["state"], &writing["error"]),
        (&json!("failed"), &json!(sentence))
    );
    assert_eq!(writing["checks"][0]["code"], "tool-network");
    assert_eq!(writing["outputTokens"], 1400, "what it cost stays known");
    assert_eq!(
        (&article["tool"], &article["revision"]),
        (&json!(null), &json!(1))
    );

    let article = desk.written("<p>Better than Acme Booking</p>").await;
    let sentence = "The mini-tool the model wrote was not saved. Mentions \"Acme Booking\", which the content settings exclude. Ask again.";
    assert_eq!(article["toolWriting"]["error"], sentence);

    // A warning is for the person who approves, so the tool is kept.
    let article = desk.written("<form><input></form>").await;
    assert_eq!(article["toolWriting"]["state"], "done");
    assert_eq!(article["revision"], 2);
}

#[tokio::test]
async fn the_tool_somebody_set_meanwhile_stays() {
    let desk = desk().await;
    desk.model.answers(answer(CALCULATOR));
    let (_, attempt) = desk.write(json!({})).await;
    let mine = json!({ "revision": 1, "title": "Mine", "html": "<p>Mine</p>" });
    let (status, _) = desk.set(mine).await;
    assert_eq!(status, StatusCode::OK);
    desk.work(&attempt).await.expect("the model answered");
    let article = desk.read().await;
    let sentence = "Someone changed the mini-tool while Pinler wrote one, so the article keeps theirs. Ask again to replace it.";
    assert_eq!(article["toolWriting"]["error"], sentence);
    assert_eq!(article["tool"]["title"], "Mine");
}

#[tokio::test]
async fn a_failed_tool_says_why_and_one_request_is_one_attempt() {
    let desk = desk().await;
    let limited = "Test writer is over its rate limit.";
    let failed = ModelError::Unavailable.error("429").person(limited);
    desk.model.push(Err(failed));
    let click = Some("price-of-the-first-click");
    let (_, first) = desk.write_keyed(json!({}), click).await;
    desk.work(&first).await.expect_err("the log says why");
    assert_eq!(desk.read().await["toolWriting"]["error"], limited);
    let (status, again) = desk.write_keyed(json!({}), click).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        (&again["id"], &again["state"]),
        (&first["id"], &json!("failed"))
    );
    let other = json!({ "description": "A deposit calculator" });
    let refused = message(desk.write_keyed(other, click).await);
    let sentence = "This idempotency key belongs to another request.";
    assert_eq!(refused, (409, sentence.to_owned()));

    let (_, second) = desk.write(json!({})).await;
    desk.model.answers_what_nobody_can_keep();
    let failed = desk.work(&second).await;
    failed.expect_err("the answer could not be kept");
    let cx = desk.plan.server.host.context(&ContentModule);
    let declared = ContentModule.jobs();
    let job = desk.job(&second);
    let ended = declared[1]
        .handler
        .ended(&cx, &job, &JobEnd::PastLimit)
        .await;
    ended.expect("the attempt ends");
    let sentence = "Writing the mini-tool was interrupted. Check the model usage on your account before asking again.";
    assert_eq!(desk.read().await["toolWriting"]["error"], sentence);
    desk.work(&second).await.expect("nothing left to do");
    assert_eq!(desk.model.asked().len(), 2);

    let (_, third) = desk.write(json!({})).await;
    let job = desk.job(&third);
    let log = "the database went away".to_owned();
    let end = JobEnd::Failed { log };
    let ended = declared[1].handler.ended(&cx, &job, &end).await;
    ended.expect("the attempt ends");
    let sentence = "Pinler could not finish this mini-tool. Ask again.";
    assert_eq!(desk.read().await["toolWriting"]["error"], sentence);
}

#[tokio::test]
async fn a_lost_answer_about_a_tool_is_read_again_after_the_model_was_disconnected() {
    let mut desk = desk().await;
    let (_, first) = desk.write_keyed(json!({}), Some("the-click")).await;
    desk.plan.server = disconnected(desk.plan.server);
    let (status, again) = desk.write_keyed(json!({}), Some("the-click")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{again}");
    assert_eq!(again["id"], first["id"]);
    let (status, _) = desk.write_keyed(json!({}), Some("another-click")).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a new request needs the model"
    );
}

#[tokio::test]
async fn a_person_sees_what_a_tool_uses_before_it_starts() {
    let desk = desk().await;
    let path = format!(
        "{}/tool/price?writerId={WRITER}&description=A%20tip%20calculator",
        desk.article
    );
    let price = desk.plan.done(Method::GET, &path, None).await;
    let sent = price["charactersSent"].as_u64().expect("a number");
    let expected = json!({
        "writerId": WRITER, "most": [{ "amount": 32_000, "unit": "tokens in the answer" }],
        "mostUsd": null, "service": "Example Models", "charactersSent": sent, "longestSeconds": 900,
        "month": { "month": "2026-03", "units": 1, "reservedUnits": 0, "limit": null, "remaining": null },
    });
    assert_eq!(price, expected);
    assert!(sent > 2_000, "the rules and the article are counted");
    assert_eq!(desk.model.asked().len(), 0);
}

#[tokio::test]
async fn an_answer_that_was_cut_off_asks_for_a_smaller_tool() {
    let desk = desk().await;
    let mut cut = ChatReply::text("{ \"title\": \"Tips\", \"html\": \"<label>");
    cut.stop = Stop::TokenLimit;
    cut.output_tokens = Some(32_000);
    desk.model.push(Ok(cut));
    let (_, attempt) = desk.write(json!({})).await;
    desk.work(&attempt).await.expect("the model answered");
    let writing = desk.read().await["toolWriting"].clone();
    let sentence = "The model reached the most it may answer before the mini-tool was whole. Ask for a smaller tool.";
    assert_eq!(
        (&writing["error"], &writing["outputTokens"]),
        (&json!(sentence), &json!(32_000))
    );
}

impl Desk {
    async fn row(&self, txn: &TenantTxn) -> article::Model {
        let id = self.article.split('/').next_back();
        let id = id.and_then(|id| Uuid::parse_str(id).ok()).expect("an id");
        let row = find(txn, self.plan.project, id).await;
        row.expect("a read").expect("the article")
    }

    async fn txn(&self) -> TenantTxn {
        let cx = self.plan.server.host.context(&ContentModule);
        let txn = cx.txn(&TenantScope::of(&self.plan.person)).await;
        txn.expect("a transaction")
    }
}

#[tokio::test]
async fn two_requests_of_one_moment_start_one_attempt() {
    let desk = desk().await;
    let attempt = |id| NewToolAttempt {
        id: Uuid::from_u128(id),
        request: None,
        writer: WRITER.to_owned(),
        description: ASKED.to_owned(),
        height: None,
    };
    let (one, other) = (desk.txn().await, desk.txn().await);
    let row = desk.row(&one).await;
    let first = queue(&one, &row, attempt(1), TEST_NOW).await;
    assert!(first.expect("a write").is_some());
    // The second one waits for the first, and then the table refuses it.
    let first_ends = async { one.commit().await.expect("kept") };
    let second = queue(&other, &row, attempt(2), TEST_NOW);
    let (second, ()) = tokio::join!(second, first_ends);
    assert_eq!(second.expect("an answer").map(|row| row.id), None);
}

/// The tool is paid when it arrives, so it goes into what somebody saves in the same moment.
#[tokio::test]
async fn a_change_of_the_same_moment_does_not_lose_the_tool() {
    let desk = desk().await;
    desk.model.answers(answer(CALCULATOR));
    let (_, attempt) = desk.write(json!({})).await;
    let txn = desk.txn().await;
    let row = desk.row(&txn).await;
    let mut draft = Draft::of_article(&row).expect("a draft");
    draft.title = "How much to tip".to_owned();
    let next = NextVersion {
        version: Uuid::from_u128(77),
        draft,
        checks: Checks::default(),
        origin: ArticleOrigin::Manual,
        approved_at: None,
    };
    let saved = save(&txn, &row, next, TEST_NOW).await.expect("a write");
    assert_eq!(saved.map(|row| row.revision), Ok(2));
    // The writing reaches the article while this change is not kept yet.
    let kept = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        txn.commit().await.expect("kept");
    };
    let (written, ()) = tokio::join!(desk.work(&attempt), kept);
    written.expect("the tool is kept");
    let article = desk.read().await;
    assert_eq!(article["toolWriting"]["state"], "done", "{article}");
    assert_eq!(
        (
            &article["revision"],
            &article["title"],
            &article["toolTitle"]
        ),
        (
            &json!(3),
            &json!("How much to tip"),
            &json!("Salon tip calculator")
        )
    );
}
