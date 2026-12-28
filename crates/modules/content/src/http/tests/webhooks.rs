// SPDX-License-Identifier: Apache-2.0
//! Webhooks: their addresses, what a site hears, and what happens when it does not answer, as the old server did it
//! (`tests/golden/api/content-webhooks.jsonl`). A made-up site stands in for the plugin that sends.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::name::PluginId;
use ever_pinler_core::principal::{Person, Role};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::Probe;
use ever_pinler_jobs::{Job, JobEnd, JobError};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_vault::{MasterKeyVault, Vault};
use ever_pinler_webhook_delivery_api::failure::{NOT_PUBLIC, codes};
use ever_pinler_webhook_delivery_api::{
    Answered, Delivery, Look, Looked, WebhookDelivery, WebhookSecret,
};
use ever_pinler_workspaces_api::KeyScope;
use time::Duration;
use uuid::Uuid;

use super::articles::{META, body, draft, slotwise_on};
use super::parts::{Taken, fill};
use super::*;
use crate::deliveries::{self, DELIVER};
use crate::tables::webhook;
use crate::{PRIVATE_HOSTS, webhooks};

const URL: &str = "https://hooks.example.com/pinler?key=made-up";
const TITLE: &str = "How to cut no-shows at a salon";
const SLUG: &str = "how-to-cut-no-shows-at-a-salon";
const ADDRESS: &str = "https://slotwise.example.com/blog/how-to-cut-no-shows-at-a-salon";

/// A site that gives the answers it was given, in order and 200 after them, and keeps what it was sent.
#[derive(Debug, Clone, Default)]
struct RecordedSite {
    answers: Arc<Mutex<VecDeque<Answer<Answered>>>>,
    sent: Arc<Mutex<Vec<Delivery>>>,
}

impl RecordedSite {
    fn push(&self, answer: Answer<Answered>) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.push_back(answer);
    }

    fn sent(&self) -> Vec<Delivery> {
        let sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.clone()
    }
}

#[async_trait]
impl WebhookDelivery for RecordedSite {
    async fn deliver(&self, _: &Call, delivery: Delivery) -> Answer<Answered> {
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.push(delivery);
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        let next = answers.pop_front();
        next.unwrap_or(Ok(Answered { status: 200 }))
    }

    async fn look(&self, _: &Call, _: Look) -> Answer<Looked> {
        Ok(Looked { inside: false })
    }
}

/// A vault with a key made up for tests, as an operator sets one.
fn vault() -> Arc<dyn Vault> {
    let values = HashMap::from([("PINLER_CREDENTIALS_SECRET".to_owned(), "7a".repeat(32))]);
    let env = Env::from_source(values).declared(&MasterKeyVault::variables());
    let vault = MasterKeyVault::read(&env.expect("its variables")).expect("a key");
    Arc::new(vault)
}

/// A project with a site that listens, and an approved article.
struct Desk {
    plan: Plan,
    site: RecordedSite,
    article: Value,
    path: String,
    hash: String,
}

async fn desk() -> Desk {
    let site = RecordedSite::default();
    let about = Manifest::plugin(
        PluginId::from_static("test.webhooks"),
        "Test webhooks",
        "Sends in tests.",
        Version::new(0, 1, 0),
    );
    let mut server = server().await;
    let sender: Arc<dyn WebhookDelivery> = Arc::new(site.clone());
    server.host = server
        .host
        .vault(vault())
        .plugin::<dyn WebhookDelivery>(about, sender);
    let (plan, [first, _]) = slotwise_on(plan_on(server)).await;
    let address = json!({ "articleAddress": "https://slotwise.example.com/blog/{slug}" });
    plan.done(Method::PATCH, "site", Some(address)).await;
    let (article, path) = plan.article(&first, draft("")).await;
    let hash = plan.approved(&path).await;
    Desk {
        plan,
        site,
        article,
        path,
        hash,
    }
}

impl Plan {
    async fn add_webhook(&self, url: &str) -> Value {
        let body = Some(json!({ "url": url }));
        let (status, added) = self.call(Method::POST, "webhooks", body).await;
        assert_eq!(status, StatusCode::CREATED, "{added}");
        added
    }
}

/// The path of a webhook.
fn at(webhook: &Value) -> String {
    format!("webhooks/{}", webhook["id"].as_str().expect("an id"))
}

impl Desk {
    async fn publish(&self) {
        let read = Some(json!({ "contentHash": self.hash }));
        let path = format!("{}/publish", self.path);
        self.plan.done(Method::POST, &path, read).await;
    }

    async fn unpublish(&self) {
        let path = format!("{}/unpublish", self.path);
        self.plan.done(Method::POST, &path, None).await;
    }

    async fn heard(&self, webhook: &Value) -> Vec<Value> {
        let path = format!("{}/deliveries", at(webhook));
        let listed = self.plan.done(Method::GET, &path, None).await;
        listed.as_array().expect("a list").clone()
    }

    /// The queued job of a delivery.
    fn job(&self, delivery: &Value) -> Job {
        let id = delivery["id"].as_str();
        let id = id.and_then(|id| Uuid::parse_str(id).ok());
        let mut jobs = self.plan.server.host.jobs().into_iter();
        jobs.find(|job| job.kind == DELIVER && job.record == id)
            .expect("the job of the delivery")
    }

    async fn work(&self, delivery: &Value, attempt: u32) -> Result<(), JobError> {
        let cx = self.plan.server.host.context(&ContentModule);
        let job = Job {
            attempt,
            ..self.job(delivery)
        };
        let declared = ContentModule.jobs().into_iter();
        let mut declared = declared.filter(|one| one.kind == DELIVER);
        let declared = declared.next().expect("the kind of job");
        declared.handler.run(&cx, &job).await
    }
}

#[tokio::test]
async fn an_address_is_refused_in_the_old_sentences() {
    let desk = desk().await;
    for (url, sentence) in [
        (
            "ftp://hooks.example.com/pinler",
            "The webhook address must start with https://.",
        ),
        (
            "http://hooks.example.com/pinler",
            "The webhook address must start with https://.",
        ),
        (
            "not an address",
            "Enter the full address of the webhook, starting with https://.",
        ),
        (
            "https://user:secret@hooks.example.com/pinler",
            "Leave the user name and password out of the address. Pinler signs every request instead.",
        ),
    ] {
        let body = Some(json!({ "url": url }));
        let refused = desk.plan.refusal(Method::POST, "webhooks", body).await;
        assert_eq!(refused, (400, sentence.to_owned()), "{url}");
    }
    assert_eq!(
        desk.plan.done(Method::GET, "webhooks", None).await,
        json!([])
    );
}

#[tokio::test]
async fn the_secret_is_shown_once_and_kept_sealed() {
    let desk = desk().await;
    let added = desk.plan.add_webhook(&format!("  {URL} ")).await;
    let secret = added["secret"].as_str().expect("a secret");
    assert!(WebhookSecret::parse(secret).is_ok_and(|secret| secret.key().len() == 32));
    let mut shown = added.clone();
    shown.as_object_mut().expect("a webhook").remove("secret");
    let expected = json!({ "id": added["id"], "url": URL, "enabled": true, "createdAt": NOW, "updatedAt": NOW });
    assert_eq!(shown, expected);
    let listed = desk.plan.done(Method::GET, "webhooks", None).await;
    assert_eq!(listed, json!([expected]));

    let cx = desk.plan.server.host.context(&ContentModule);
    let scope = TenantScope::of(&desk.plan.person);
    let txn = cx.txn(&scope).await.expect("a transaction");
    let kept = webhooks::all(&txn, desk.plan.project).await.expect("rows");
    txn.rollback().await.expect("read");
    let sealed = kept[0].sealed_secret.clone().expect("a sealed secret");
    let key = secret.trim_start_matches("whsec_").as_bytes();
    assert!(!sealed.windows(key.len()).any(|part| part == key));
    let opened = webhooks::secret_of(cx.vault(), scope.workspace(), &kept[0]);
    assert_eq!(opened.expect("it opens").reveal(), secret);
    let elsewhere = webhook::Model {
        id: Uuid::from_u128(9),
        ..kept[0].clone()
    };
    let opened = webhooks::secret_of(cx.vault(), scope.workspace(), &elsewhere);
    assert!(opened.is_err(), "a copied secret opens nothing");

    let entries = desk.plan.server.host.audit();
    let entry = entries.last().expect("an entry");
    assert_eq!(entry.entry_type.as_str(), "content.webhook.added");
    let written = format!("{entry:?}");
    assert!(written.contains("hooks.example.com") && !written.contains("made-up"));
}

#[tokio::test]
async fn a_secret_moves_with_its_workspace_and_stays_out_of_an_export() {
    let desk = desk().await;
    let added = desk.plan.add_webhook(URL).await;
    let cx = desk.plan.server.host.context(&ContentModule);
    let data = ContentModule.data_plan().expect("a plan");
    let owner = desk.plan.server.database.owner().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let txn = owner.txn().await.expect("a transaction");
    let mut taken = Taken::default();
    let exported = data.export(&cx, &txn, acme, &mut taken).await;
    exported.expect("exported");
    let of_webhook = |(table, _): &&(String, Value)| table == "content_webhooks";
    let (_, row) = taken.0.iter().find(of_webhook).expect("the webhook");
    assert_eq!((&row["url"], row.get("sealed_secret")), (&json!(URL), None));

    let moved = data.relocate(&cx, &txn, acme, birch).await;
    moved.expect("moved");
    txn.commit().await.expect("kept");
    let scope = TenantScope::for_workspace(birch);
    let txn = cx.txn(&scope).await.expect("a transaction");
    let there = webhooks::all(&txn, desk.plan.project).await.expect("rows");
    txn.rollback().await.expect("read");
    let opened = webhooks::secret_of(cx.vault(), birch, &there[0]);
    assert_eq!(opened.expect("it opens").reveal(), added["secret"]);
    assert!(webhooks::secret_of(cx.vault(), acme, &there[0]).is_err());
}

#[tokio::test]
async fn a_project_keeps_ten_webhooks_and_a_removed_one_makes_room() {
    let desk = desk().await;
    let mut added = Vec::new();
    for one in 0..10 {
        let url = format!("https://hooks.example.com/{one}");
        added.push(desk.plan.add_webhook(&url).await);
    }
    let full = || Some(json!({ "url": "https://hooks.example.com/full" }));
    let refused = desk.plan.refusal(Method::POST, "webhooks", full()).await;
    let sentence = "A project keeps at most 10 webhooks. Remove one first.";
    assert_eq!(refused, (409, sentence.to_owned()));
    let removed = desk.plan.done(Method::DELETE, &at(&added[3]), None).await;
    assert_eq!(removed["enabled"], false);
    desk.plan
        .add_webhook("https://hooks.example.com/full")
        .await;
    let listed = desk.plan.done(Method::GET, "webhooks", None).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(10));
}

#[tokio::test]
async fn an_operator_opens_the_own_network_and_plain_http() {
    let mut server = server().await;
    let values = HashMap::from([(PRIVATE_HOSTS.to_owned(), "true".to_owned())]);
    let env = Env::from_source(values).declared(&ContentModule.manifest().env);
    server.host = server
        .host
        .vault(vault())
        .env(env.expect("the setting is declared"));
    let plan = plan_on(server);
    let added = plan.add_webhook("http://127.0.0.1:9/pinler").await;
    assert_eq!(added["url"], "http://127.0.0.1:9/pinler");
}

#[tokio::test]
async fn an_installation_without_a_sealing_key_says_what_is_missing() {
    let plan = plan().await;
    let body = Some(json!({ "url": URL }));
    let (status, sentence) = plan.refusal(Method::POST, "webhooks", body).await;
    assert_eq!(status, 503);
    assert!(sentence.ends_with("Whoever runs it can set PINLER_CREDENTIALS_SECRET."));
}

#[tokio::test]
async fn a_site_hears_of_a_published_article_and_a_failed_try_is_made_again() {
    let desk = desk().await;
    let webhook = desk.plan.add_webhook(URL).await;
    desk.site.push(Ok(Answered { status: 500 }));
    desk.publish().await;
    let queued = desk.heard(&webhook).await.remove(0);
    let expected = json!({
        "id": queued["id"], "webhookId": webhook["id"], "articleId": desk.article["id"], "event": "article.published",
        "revision": 1, "state": "queued", "attempts": 0, "availableAt": NOW, "responseStatus": null, "error": null,
        "deliveredAt": null, "createdAt": NOW, "updatedAt": NOW, "articleTitle": TITLE,
    });
    assert_eq!(queued, expected);
    assert!(desk.site.sent().is_empty(), "the job sends it");

    let failed = desk.work(&queued, 1).await;
    assert!(matches!(failed, Err(JobError::Retry { wait: None, .. })));
    let mut later = expected.clone();
    later["attempts"] = json!(1);
    later["availableAt"] = json!("2026-03-02T09:01:00.000Z");
    later["responseStatus"] = json!(500);
    later["error"] = json!("The site answered 500.");
    assert_eq!(desk.heard(&webhook).await, [later]);

    let retry = format!("deliveries/{}/retry", queued["id"].as_str().expect("an id"));
    let again = desk.plan.done(Method::POST, &retry, None).await;
    assert_eq!(again, expected, "a fresh set of tries");
    desk.work(&queued, 1).await.expect("delivered");
    let done = desk.heard(&webhook).await.remove(0);
    assert_eq!(
        (&done["state"], &done["attempts"], &done["responseStatus"]),
        (&json!("delivered"), &json!(1), &json!(200))
    );
    assert_eq!(
        (&done["deliveredAt"], &done["error"]),
        (&json!(NOW), &Value::Null)
    );
    desk.work(&queued, 2).await.expect("nothing left to do");
    assert_eq!(desk.site.sent().len(), 2);
}

#[tokio::test]
async fn the_request_is_signed_and_holds_the_article_of_the_event() {
    let desk = desk().await;
    let webhook = desk.plan.add_webhook(URL).await;
    desk.publish().await;
    let queued = desk.heard(&webhook).await.remove(0);
    // A newer draft waits already. The site still gets the version that was published.
    let edit =
        json!({ "revision": 1, "title": "Another title", "markdown": body("\n\nOne more line.") });
    desk.plan.done(Method::PATCH, &desk.path, Some(edit)).await;
    desk.work(&queued, 1).await.expect("delivered");

    let sent = desk.site.sent().remove(0);
    assert_eq!(sent.id.as_str(), queued["id"].as_str().expect("an id"));
    assert_eq!(sent.event.as_str(), "article.published");
    assert_eq!(sent.url.as_str(), URL);
    let secret = WebhookSecret::parse(webhook["secret"].as_str().expect("a secret"));
    let signed = Delivery::sign(
        sent.id.clone(),
        sent.event.clone(),
        sent.url.clone(),
        sent.body.clone(),
        &secret.expect("a secret"),
        TEST_NOW,
    );
    assert_eq!(
        sent,
        signed.expect("signed"),
        "the secret a person saw signs it"
    );
    let told: Value = serde_json::from_str(&sent.body).expect("JSON");
    let html = told["article"]["html"].as_str().expect("a body").to_owned();
    let start = "<p>Salon no-shows cost a chair a full slot.</p>\n<h2>Reminders</h2>";
    assert!(html.starts_with(start), "{html}");
    let expected = json!({
        "id": queued["id"], "event": "article.published", "occurredAt": NOW,
        "projectId": desk.plan.project.uuid(),
        "article": {
            "id": desk.article["id"], "kind": "article", "slug": SLUG, "url": ADDRESS, "title": TITLE,
            "metaDescription": META, "markdown": body(""), "html": html, "language": "en", "revision": 1,
            "sources": [], "cover": null, "tool": null,
        },
    });
    assert_eq!(told, expected);
    let members = ["id", "event", "occurredAt", "projectId", "article"];
    let places = members.map(|name| sent.body.find(&format!("\"{name}\":")));
    assert!(places.is_sorted(), "the members keep their order");
}

#[tokio::test]
async fn an_article_that_goes_down_is_told_with_five_members() {
    let desk = desk().await;
    desk.publish().await;
    let webhook = desk.plan.add_webhook(URL).await;
    assert!(desk.heard(&webhook).await.is_empty(), "from then on");
    desk.unpublish().await;
    let queued = desk.heard(&webhook).await.remove(0);
    assert_eq!(queued["event"], "article.unpublished");
    desk.work(&queued, 1).await.expect("delivered");
    let told: Value = serde_json::from_str(&desk.site.sent()[0].body).expect("JSON");
    let gone = json!({ "id": desk.article["id"], "kind": "article", "slug": SLUG, "url": ADDRESS, "revision": 1 });
    assert_eq!(told["article"], gone);
    desk.unpublish().await;
    assert_eq!(desk.heard(&webhook).await.len(), 1, "nothing changed");
}

#[tokio::test]
async fn a_site_that_keeps_failing_is_asked_six_times_each_later_than_the_one_before() {
    let desk = desk().await;
    let webhook = desk.plan.add_webhook(URL).await;
    desk.publish().await;
    let queued = desk.heard(&webhook).await.remove(0);
    let waits = ["09:01", "09:05", "09:30", "11:00", "21:00"];
    for (attempt, wait) in (1..).zip(waits) {
        desk.site.push(Ok(Answered { status: 503 }));
        let failed = desk.work(&queued, attempt).await;
        assert!(failed.is_err(), "try {attempt}");
        let now = desk.heard(&webhook).await.remove(0);
        let due = format!("2026-03-02T{wait}:00.000Z");
        assert_eq!(
            (&now["state"], &now["attempts"], &now["availableAt"]),
            (&json!("queued"), &json!(attempt), &json!(due))
        );
    }
    desk.site.push(Ok(Answered { status: 503 }));
    desk.work(&queued, 6).await.expect("the last one");
    let last = desk.heard(&webhook).await.remove(0);
    assert_eq!(
        (&last["state"], &last["attempts"], &last["error"]),
        (
            &json!("failed"),
            &json!(6),
            &json!("The site answered 503.")
        )
    );
    assert_eq!(desk.site.sent().len(), 6);
}

#[tokio::test]
async fn a_site_on_a_private_address_is_refused_with_its_sentence() {
    let desk = desk().await;
    let webhook = desk.plan.add_webhook(URL).await;
    desk.publish().await;
    let queued = desk.heard(&webhook).await.remove(0);
    let refused = CallError::retry(codes::NOT_PUBLIC, "127.0.0.1 is private").person(NOT_PUBLIC);
    desk.site.push(Err(refused));
    assert!(desk.work(&queued, 1).await.is_err());
    let now = desk.heard(&webhook).await.remove(0);
    let sentence = "The site must resolve exclusively to public internet addresses.";
    assert_eq!(
        (&now["state"], &now["error"], &now["responseStatus"]),
        (&json!("queued"), &json!(sentence), &Value::Null)
    );
}

#[tokio::test]
async fn a_webhook_that_is_off_or_removed_hears_nothing() {
    let desk = desk().await;
    let webhook = desk.plan.add_webhook(URL).await;
    let other = desk
        .plan
        .add_webhook("https://hooks.example.com/other")
        .await;
    desk.publish().await;
    let waiting = desk.heard(&webhook).await.remove(0);
    let dropped = desk.heard(&other).await.remove(0);
    let off = Some(json!({ "enabled": false }));
    let off = desk.plan.done(Method::PATCH, &at(&webhook), off).await;
    assert_eq!(off["enabled"], false);
    desk.work(&waiting, 1).await.expect("nobody is asked");
    let failed = desk.heard(&webhook).await.remove(0);
    let sentence = "The webhook was turned off. Turn it on and send the event again.";
    assert_eq!(
        (&failed["state"], &failed["error"]),
        (&json!("failed"), &json!(sentence))
    );
    let retry = format!(
        "deliveries/{}/retry",
        waiting["id"].as_str().expect("an id")
    );
    let refused = desk.plan.refusal(Method::POST, &retry, None).await;
    let sentence = "Turn the webhook on before sending this event again.";
    assert_eq!(refused, (409, sentence.to_owned()));

    desk.plan.done(Method::DELETE, &at(&other), None).await;
    desk.work(&dropped, 1).await.expect("nobody is asked");
    let retry = format!(
        "deliveries/{}/retry",
        dropped["id"].as_str().expect("an id")
    );
    let refused = desk.plan.refusal(Method::POST, &retry, None).await;
    assert_eq!(refused, (404, "Delivery was not found.".to_owned()));
    let gone = (404, "Webhook was not found.".to_owned());
    for (method, path) in [
        (Method::GET, format!("{}/deliveries", at(&other))),
        (Method::DELETE, at(&other)),
    ] {
        assert_eq!(desk.plan.refusal(method, &path, None).await, gone, "{path}");
    }
    desk.unpublish().await;
    assert_eq!(
        desk.heard(&webhook).await.len(),
        1,
        "nothing is queued while it is off"
    );
    assert_eq!(desk.site.sent().len(), 0);
}

#[tokio::test]
async fn an_event_that_is_being_sent_is_not_sent_twice() {
    let desk = desk().await;
    let webhook = desk.plan.add_webhook(URL).await;
    desk.publish().await;
    let queued = desk.heard(&webhook).await.remove(0);
    let id = Uuid::parse_str(queued["id"].as_str().expect("an id")).expect("an id");
    let cx = desk.plan.server.host.context(&ContentModule);
    let scope = TenantScope::of(&desk.plan.person);
    let begin = async |attempt: i32| {
        let txn = cx.txn(&scope).await.expect("a transaction");
        let until = TEST_NOW + Duration::minutes(2);
        let begun = deliveries::begin(&txn, id, attempt, until, TEST_NOW).await;
        txn.commit().await.expect("kept");
        begun.expect("an answer").is_some()
    };
    assert!(begin(1).await);
    assert!(!begin(1).await, "another job of the same try");
    let retry = format!("deliveries/{id}/retry");
    let refused = desk.plan.refusal(Method::POST, &retry, None).await;
    let sentence = "Pinler is sending this event right now. Read it again in a moment.";
    assert_eq!(refused, (409, sentence.to_owned()));
    // The server stopped in the middle. The next try of the job takes it over.
    desk.work(&queued, 2).await.expect("delivered");
    assert_eq!(desk.heard(&webhook).await[0]["state"], "delivered");
}

#[tokio::test]
async fn a_job_that_is_given_up_leaves_a_sentence() {
    let desk = desk().await;
    let webhook = desk.plan.add_webhook(URL).await;
    desk.publish().await;
    let queued = desk.heard(&webhook).await.remove(0);
    let cx = desk.plan.server.host.context(&ContentModule);
    let mut declared = ContentModule.jobs().into_iter();
    let declared = declared.find(|one| one.kind == DELIVER).expect("the kind");
    let job = desk.job(&queued);
    let ended = declared.handler.ended(&cx, &job, &JobEnd::Cancelled);
    ended.await.expect("ended");
    let failed = desk.heard(&webhook).await.remove(0);
    let sentence = "Pinler could not finish sending this event. Send it again.";
    assert_eq!(
        (&failed["state"], &failed["error"]),
        (&json!("failed"), &json!(sentence))
    );
}

#[tokio::test]
async fn visitors_need_an_account_to_connect_a_site() {
    let desk = desk().await;
    let webhook = desk.plan.add_webhook(URL).await;
    let principal = |caller| Principal {
        workspace: desk.plan.person.workspace.clone(),
        caller,
    };
    let visitor = principal(Caller::Visitor {
        person: Person {
            id: PersonId::from(Uuid::from_u128(5)),
            own_workspace: desk.plan.person.workspace.id,
            role: Role::Owner,
        },
        expires_at: None,
    });
    let key = principal(Caller::IntegrationKey {
        id: KeyId(Uuid::from_u128(7)),
        scopes: BTreeSet::from([KeyScope::Read.name()]),
    });
    let grants = || Grants::new(KeyScope::declared(), Vec::new());
    let one = at(&webhook);
    let add = json!({ "url": "https://hooks.example.com/visitor" });
    let off = json!({ "enabled": false });
    for (caller, method, path, body, status, code) in [
        (&visitor, Method::GET, "webhooks", None, 200, ""),
        (
            &visitor,
            Method::POST,
            "webhooks",
            Some(&add),
            403,
            "ACCOUNT_REQUIRED",
        ),
        (
            &visitor,
            Method::PATCH,
            one.as_str(),
            Some(&off),
            403,
            "ACCOUNT_REQUIRED",
        ),
        (&key, Method::GET, "webhooks", None, 403, "key_not_allowed"),
        (&visitor, Method::DELETE, one.as_str(), None, 200, ""),
    ] {
        let address = format!("/v1/projects/{}/content/{path}", desk.plan.project.uuid());
        let request = Request::builder().method(method.clone()).uri(&address);
        let request = request.header(header::CONTENT_TYPE, "application/json");
        let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
        let request = request.body(body).expect("a request");
        let host = &desk.plan.server.host;
        let answer = host.send_guarded(&ContentModule, grants(), Some(caller), request);
        let answer = answer.await;
        let found = answer.status().as_u16();
        let answer = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        let answer: Value = serde_json::from_slice(&answer).unwrap_or(Value::Null);
        assert_eq!(found, status, "{method} {path}: {answer}");
        if !code.is_empty() {
            assert_eq!(answer["code"], code, "{method} {path}: {answer}");
        }
    }
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_webhooks_of_another() {
    let database = TestDatabase::migrated(ContentModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let [_, birch] = two_workspaces();
    let id = birch.id.uuid();
    let project = ProjectId::from(id);
    let every = async |txn: &TenantTxn| webhooks::all(txn, project).await;
    probe.read("the webhooks", every).await.expect("no leak");
    let one = async |txn: &TenantTxn| webhooks::find(txn, project, id).await;
    probe.read("a webhook", one).await.expect("no leak");
    let sent = async |txn: &TenantTxn| deliveries::by_id(txn, id).await;
    probe.read("a delivery", sent).await.expect("no leak");
    let begin = async |txn: &TenantTxn| deliveries::begin(txn, id, 1, TEST_NOW, TEST_NOW).await;
    let start = probe.write("the start of a try", begin);
    start.await.expect("no leak");
}

#[test]
fn the_demo_connects_no_site() {
    let sentence =
        "The demo does not publish anywhere. Open your own workspace to connect your site.";
    for (method, path) in [
        ("post", "webhooks"),
        ("patch", "webhooks/{webhookId}"),
        ("post", "deliveries/{deliveryId}/retry"),
    ] {
        assert_eq!(demo_refusal(method, path), sentence, "{method} {path}");
    }
    assert_eq!(demo_refusal("get", "webhooks"), Value::Null);
}
