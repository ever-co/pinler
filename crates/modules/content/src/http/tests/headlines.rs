// SPDX-License-Identifier: Apache-2.0
//! Headlines added, listed, changed and decided, and the queue they make, as the old server answered
//! (`tests/golden/api/content-plan.jsonl`).

use ever_pinler_core::scope::TenantScope;
use sea_orm::ActiveValue::Set;
use sea_orm::{ActiveModelTrait as _, IntoActiveModel as _};
use uuid::Uuid;

use super::*;
use crate::headlines::{find, insert};
use crate::planned::NewHeadline;
use crate::tables::kinds::{HeadlineOrigin, HeadlineState, SourceKind};

const HEADLINES: &str = "headlines";
const QUEUE: &str = "queue";

impl Plan {
    async fn settings(&self, settings: Value) {
        self.done(Method::PUT, "settings", Some(settings)).await;
    }

    /// Adds headlines that all pass and answers their ids.
    pub(super) async fn add(&self, headlines: &[&str]) -> Vec<String> {
        let items = headlines.iter().map(|text| json!({ "headline": text }));
        let sent = json!({ "headlines": items.collect::<Vec<Value>>() });
        let added = self.done(Method::POST, HEADLINES, Some(sent)).await;
        assert_eq!(added["skipped"], json!([]));
        let inserted = added["inserted"].as_array().expect("the headlines");
        let ids = inserted
            .iter()
            .map(|one| one["id"].as_str().expect("an id"));
        ids.map(str::to_owned).collect()
    }

    /// Puts a headline into a state only another part of the module reaches.
    async fn stands(&self, headline: &str, state: HeadlineState) {
        let cx = self.server.host.context(&ContentModule);
        let txn = cx.txn(&TenantScope::of(&self.person)).await;
        let txn = txn.expect("a transaction");
        let id = Uuid::parse_str(headline).expect("an id");
        let row = find(&txn, self.project, id).await.expect("a read");
        let mut row = row.expect("the headline").into_active_model();
        row.state = Set(state);
        row.update(txn.conn()).await.expect("changed");
        txn.commit().await.expect("kept");
    }
}

fn one(headline: &str) -> String {
    format!("headlines/{headline}")
}

fn names(list: &Value) -> Vec<&str> {
    let rows = list.as_array().expect("a list").iter();
    rows.map(|row| row["headline"].as_str().unwrap_or_default())
        .collect()
}

#[tokio::test]
async fn adding_headlines_inserts_what_passes_and_gives_a_reason_for_the_rest() {
    let plan = plan().await;
    plan.settings(json!({ "avoid": ["medical advice"], "excludedCompetitors": ["Acme Booking"] }))
        .await;
    let long = "x".repeat(161);
    let brief = "b".repeat(5001);
    let sent = json!({ "headlines": [
        { "headline": "How to cut no-shows at a salon", "brief": "Use our 2026 reminder data.", "keyword": "salon no-shows" },
        { "headline": "Best booking apps for salons 2025" },
        { "headline": "Best booking apps for salons 2026" },
        { "headline": "how to cut NO-SHOWS at a salon!" },
        { "headline": "Salon pricing guide", "slug": "how-to-cut-no-shows-at-a-salon" },
        { "headline": "Medical advice for stylists" },
        { "headline": "Acme Booking alternatives" },
        { "headline": "   " },
        { "headline": long },
        { "headline": "Gift cards", "slug": "Gift Cards" },
        { "headline": "Gift cards", "tone": "warm" },
        { "headline": "Gift cards", "brief": brief },
        { "headline": "Deposit policies", "slug": "deposits" },
    ] });
    let added = plan.done(Method::POST, HEADLINES, Some(sent)).await;
    let inserted = added["inserted"].as_array().expect("the headlines");
    let first = json!({
        "id": inserted[0]["id"], "projectId": plan.project.uuid(),
        "headline": "How to cut no-shows at a salon", "slug": "how-to-cut-no-shows-at-a-salon",
        "brief": "Use our 2026 reminder data.", "keyword": "salon no-shows", "origin": "added",
        "evidence": null, "source": null, "state": "scheduled", "prioritized": false,
        "scheduledAt": NOW, "decidedAt": null, "createdAt": NOW, "updatedAt": NOW,
    });
    assert_eq!(inserted[0], first);
    let slugs: Vec<&Value> = inserted.iter().map(|one| &one["slug"]).collect();
    let expected = [
        "how-to-cut-no-shows-at-a-salon",
        "best-booking-apps-for-salons-2025",
        "deposits",
    ];
    assert_eq!(slugs, expected);
    let repeated = "The same headline or slug appears earlier in this request.";
    let skipped = json!([
        { "index": 2, "headline": "Best booking apps for salons 2026", "code": "duplicate-in-request", "reason": repeated },
        { "index": 3, "headline": "how to cut NO-SHOWS at a salon!", "code": "duplicate-in-request", "reason": repeated },
        { "index": 4, "headline": "Salon pricing guide", "code": "duplicate-in-request", "reason": repeated },
        { "index": 5, "headline": "Medical advice for stylists", "code": "avoided-topic", "reason": "The settings avoid \"medical advice\"." },
        { "index": 6, "headline": "Acme Booking alternatives", "code": "excluded-competitor", "reason": "The settings exclude \"Acme Booking\"." },
        { "index": 7, "headline": null, "code": "empty-headline", "reason": "Give the headline some words." },
        { "index": 8, "headline": long, "code": "headline-too-long", "reason": "Keep the headline within 160 characters." },
        { "index": 9, "headline": "Gift cards", "code": "invalid-slug", "reason": "Give a slug of lowercase letters, digits and single hyphens." },
        { "index": 10, "headline": null, "code": "invalid-item", "reason": "Unknown field tone." },
        { "index": 11, "headline": "Gift cards", "code": "brief-too-long", "reason": "Keep the brief within 5000 characters." },
    ]);
    assert_eq!(added["skipped"], skipped);
    assert_eq!(added["summary"], json!({ "inserted": 3, "skipped": 10 }));

    let again = json!({ "headlines": [
        { "headline": "How to cut no-shows at a salon" },
        { "headline": "Best booking apps for salons 2027" },
        { "headline": "Refund rules", "slug": "deposits" },
    ] });
    let again = plan.done(Method::POST, HEADLINES, Some(again)).await;
    let reasons = json!([
        { "index": 0, "headline": "How to cut no-shows at a salon", "code": "duplicate-headline", "reason": "The queue already has \"How to cut no-shows at a salon\"." },
        { "index": 1, "headline": "Best booking apps for salons 2027", "code": "duplicate-year-variant", "reason": "The queue already has \"Best booking apps for salons 2025\" for another year." },
        { "index": 2, "headline": "Refund rules", "code": "duplicate-slug", "reason": "Another open headline uses the slug deposits." },
    ]);
    let expected =
        json!({ "inserted": [], "skipped": reasons, "summary": { "inserted": 0, "skipped": 3 } });
    assert_eq!(again, expected);
}

#[tokio::test]
async fn a_request_adds_one_to_a_hundred_headlines() {
    let plan = plan().await;
    let many = |count: usize| {
        let items = (0..count).map(|one| json!({ "headline": format!("Topic {one}") }));
        Some(json!({ "headlines": items.collect::<Vec<Value>>() }))
    };
    for (count, sentence) in [
        (0, "headlines must contain at least 1 elements"),
        (101, "headlines must contain no more than 100 elements"),
    ] {
        let refused = plan.refusal(Method::POST, HEADLINES, many(count)).await;
        assert_eq!(refused, (400, sentence.to_owned()));
    }
    let texts = Some(json!({ "headlines": ["Gift cards"] }));
    let refused = plan.refusal(Method::POST, HEADLINES, texts).await;
    let sentence = "each value in headlines must be an object";
    assert_eq!(refused, (400, sentence.to_owned()));
    let added = plan.done(Method::POST, HEADLINES, many(100)).await;
    assert_eq!(added["summary"], json!({ "inserted": 100, "skipped": 0 }));
    let queue = plan.done(Method::GET, "queue?limit=200", None).await;
    let expected: Vec<String> = (0..100).map(|one| format!("Topic {one}")).collect();
    assert_eq!(names(&queue["items"]), expected, "in the order given");
}

#[tokio::test]
async fn the_queue_orders_prioritized_headlines_first_and_decisions_move_them() {
    let plan = plan().await;
    let settings = json!({ "paceCount": 2, "excludedCompetitors": ["Acme Booking"] });
    plan.settings(settings).await;
    let ids = plan
        .add(&[
            "Deposit policies that customers accept",
            "Reminder texts that work",
            "Waitlists for busy weeks",
        ])
        .await;
    let [deposits, reminders, waitlists] = [&ids[0], &ids[1], &ids[2]].map(|id| one(id));
    let first = json!({ "prioritized": true, "brief": "Cover Fridays." });
    let first = plan.done(Method::PATCH, &waitlists, Some(first)).await;
    assert_eq!(
        (&first["prioritized"], &first["brief"]),
        (&json!(true), &json!("Cover Fridays."))
    );

    let queue = plan.done(Method::GET, QUEUE, None).await;
    assert_eq!(queue["pace"], json!({ "count": 2, "period": "week" }));
    assert_eq!(queue["autopilot"], false);
    let counts = json!({
        "suggested": 0, "scheduled": 3, "declined": 0, "writing": 0, "written": 0, "prioritized": 1,
    });
    assert_eq!(queue["counts"], counts);
    let order = [
        "Waitlists for busy weeks",
        "Deposit policies that customers accept",
        "Reminder texts that work",
    ];
    assert_eq!(names(&queue["items"]), order);
    let mut leading = first.clone();
    leading["position"] = json!(1);
    leading["writing"] = Value::Null;
    assert_eq!(queue["items"][0], leading);
    let rest = plan.done(Method::GET, "queue?limit=1&offset=2", None).await;
    assert_eq!(names(&rest["items"]), ["Reminder texts that work"]);
    assert_eq!(rest["items"][0]["position"], 3, "counted from the start");

    for (sent, status, sentence) in [
        (
            json!({ "headline": "Deposit policies that customers accept" }),
            409,
            "The queue already has \"Deposit policies that customers accept\".",
        ),
        (
            json!({ "headline": "Acme Booking reminders" }),
            409,
            "The settings exclude \"Acme Booking\".",
        ),
        (
            json!({ "slug": "Not A Slug" }),
            400,
            "Use lowercase letters, digits and single hyphens in the slug.",
        ),
        (
            json!({ "headline": "2026" }),
            409,
            "Give the headline some words.",
        ),
    ] {
        let refused = plan.refusal(Method::PATCH, &reminders, Some(sent)).await;
        assert_eq!(refused, (status, sentence.to_owned()));
    }
    let sent = json!({ "headline": " Reminder  texts that clients answer " });
    let reworded = plan.done(Method::PATCH, &reminders, Some(sent)).await;
    assert_eq!(reworded["headline"], "Reminder texts that clients answer");
    assert_eq!(reworded["slug"], "reminder-texts-that-work");

    plan.server.host.clock().advance(time::Duration::minutes(1));
    let decline = format!("{deposits}/decline");
    let declined = plan.done(Method::POST, &decline, None).await;
    assert_eq!(declined["state"], "declined");
    assert_eq!(declined["decidedAt"], "2026-03-02T09:01:00.000Z");
    assert_eq!(declined["scheduledAt"], NOW);
    plan.server.host.clock().advance(time::Duration::minutes(1));
    let twice = plan.done(Method::POST, &decline, None).await;
    assert_eq!(twice, declined, "declining again changes nothing");
    let listed = plan
        .done(Method::GET, "headlines?state=declined", None)
        .await;
    assert_eq!(listed, json!([declined]));

    plan.add(&["Deposit policies that customers accept"]).await;
    let schedule = format!("{deposits}/schedule");
    let refused = plan.refusal(Method::POST, &schedule, None).await;
    let sentence = "Another open headline already uses this wording or slug.";
    assert_eq!(refused, (409, sentence.to_owned()));
    let kept = plan.done(Method::GET, &deposits, None).await;
    assert_eq!(kept, declined);
}

#[tokio::test]
async fn a_declined_headline_comes_back_to_the_end_of_the_queue() {
    let plan = plan().await;
    let ids = plan.add(&["Gift cards", "Deposits"]).await;
    let first = one(&ids[0]);
    let prioritized = Some(json!({ "prioritized": true }));
    plan.done(Method::PATCH, &first, prioritized).await;
    let decline = format!("{first}/decline");
    let declined = plan.done(Method::POST, &decline, None).await;
    assert_eq!(declined["prioritized"], false);
    plan.server.host.clock().advance(time::Duration::hours(1));
    let schedule = format!("{first}/schedule");
    let back = plan.done(Method::POST, &schedule, None).await;
    let then = "2026-03-02T10:00:00.000Z";
    assert_eq!(
        (&back["state"], &back["scheduledAt"]),
        (&json!("scheduled"), &json!(then))
    );
    let queue = plan.done(Method::GET, QUEUE, None).await;
    assert_eq!(names(&queue["items"]), ["Deposits", "Gift cards"]);
    plan.server.host.clock().advance(time::Duration::hours(1));
    let twice = plan.done(Method::POST, &schedule, None).await;
    assert_eq!(twice, back, "scheduling again changes nothing");
}

#[tokio::test]
async fn a_headline_being_written_goes_first_and_no_longer_changes() {
    let plan = plan().await;
    let ids = plan.add(&["Gift cards", "Deposits", "Waitlists"]).await;
    let prioritized = Some(json!({ "prioritized": true }));
    plan.done(Method::PATCH, &one(&ids[0]), prioritized).await;
    plan.stands(&ids[1], HeadlineState::Writing).await;
    plan.stands(&ids[2], HeadlineState::Written).await;
    let queue = plan.done(Method::GET, QUEUE, None).await;
    assert_eq!(names(&queue["items"]), ["Deposits", "Gift cards"]);
    let counts = json!({
        "suggested": 0, "scheduled": 1, "declined": 0, "writing": 1, "written": 1, "prioritized": 1,
    });
    assert_eq!(queue["counts"], counts);
    for (headline, state) in [(&ids[1], "writing"), (&ids[2], "written")] {
        let path = one(headline);
        let refused = plan.refusal(Method::PATCH, &path, Some(json!({ "brief": "x" })));
        let sentence = "Only a suggested or scheduled headline can change.";
        assert_eq!(refused.await, (409, sentence.to_owned()));
        let schedule = format!("{path}/schedule");
        let refused = plan.refusal(Method::POST, &schedule, None);
        let sentence = format!("A {state} headline cannot be scheduled again.");
        assert_eq!(refused.await, (409, sentence));
        let decline = format!("{path}/decline");
        let refused = plan.refusal(Method::POST, &decline, None);
        let sentence = format!("A {state} headline cannot be declined.");
        assert_eq!(refused.await, (409, sentence));
    }
}

#[tokio::test]
async fn lists_read_the_latest_change_first_and_know_their_states() {
    let plan = plan().await;
    let ids = plan.add(&["Gift cards", "Deposits", "Waitlists"]).await;
    let listed = plan.done(Method::GET, HEADLINES, None).await;
    assert_eq!(names(&listed), ["Waitlists", "Deposits", "Gift cards"]);
    plan.server.host.clock().advance(time::Duration::minutes(1));
    let brief = Some(json!({ "brief": " For birthdays. " }));
    let changed = plan.done(Method::PATCH, &one(&ids[0]), brief).await;
    assert_eq!(changed["brief"], "For birthdays.");
    let listed = plan.done(Method::GET, "headlines?limit=2", None).await;
    assert_eq!(names(&listed), ["Gift cards", "Waitlists"]);
    let cleared = Some(json!({ "brief": null }));
    let cleared = plan.done(Method::PATCH, &one(&ids[0]), cleared).await;
    assert_eq!(cleared["brief"], Value::Null);
    for (path, status, sentence) in [
        ("headlines?state=lost", 400, "Unknown headline state."),
        (
            "headlines?limit=0",
            400,
            "Page parameter outside supported range.",
        ),
        (
            "headlines/00000000-0000-4000-8000-000000000000",
            404,
            "Headline was not found.",
        ),
    ] {
        let refused = plan.refusal(Method::GET, path, None).await;
        assert_eq!(refused, (status, sentence.to_owned()), "{path}");
    }
}

#[tokio::test]
async fn an_open_headline_is_the_only_one_with_its_wording_its_slug_and_its_story() {
    let plan = plan().await;
    let cx = plan.server.host.context(&ContentModule);
    let new = |headline: &str, slug: &str| NewHeadline {
        headline: headline.to_owned(),
        slug: slug.to_owned(),
        brief: None,
        keyword: None,
        origin: HeadlineOrigin::Added,
        state: HeadlineState::Scheduled,
        evidence: None,
    };
    let keep = async |headlines: Vec<NewHeadline>| {
        let txn = cx.txn(&TenantScope::of(&plan.person)).await;
        let txn = txn.expect("a transaction");
        let kept = insert(&txn, plan.project, headlines, cx.ids(), cx.now()).await;
        txn.commit().await.expect("kept");
        let kept = kept.expect("stored").into_iter();
        kept.map(|row| row.map(|row| row.headline))
            .collect::<Vec<_>>()
    };
    keep(vec![new("Gift cards", "gift-cards")]).await;
    // As a request finds it that passed the gate before the first one stored its headline.
    let raced = vec![
        new("Gift cards!", "other"),
        new("Deposits", "deposits"),
        new("Vouchers", "gift-cards"),
    ];
    assert_eq!(keep(raced).await, [None, Some("Deposits".to_owned()), None]);

    let ids = plan.add(&["Waitlists", "Reminders"]).await;
    let tell = async |headline: &str| {
        let txn = cx.txn(&TenantScope::of(&plan.person)).await;
        let txn = txn.expect("a transaction");
        let id = Uuid::parse_str(headline).expect("an id");
        let row = find(&txn, plan.project, id).await.expect("a read");
        let mut row = row.expect("the headline").into_active_model();
        row.source_kind = Set(Some(SourceKind::News));
        row.source_url = Set(Some("https://news.example.com/salons".to_owned()));
        row.source_title = Set(Some("Salons reopen".to_owned()));
        row.source_run_id = Set(Some(Uuid::from_u128(9)));
        let told = row.update(txn.conn()).await.is_ok();
        if told {
            txn.commit().await.expect("kept");
        }
        told
    };
    assert!(tell(&ids[0]).await);
    assert!(!tell(&ids[1]).await, "one open headline per story");
    let path = format!("headlines/{}/decline", ids[0]);
    let declined = plan.done(Method::POST, &path, None).await;
    let source = json!({
        "kind": "news", "url": "https://news.example.com/salons", "title": "Salons reopen",
        "publisher": null, "publishedAt": null, "runId": Uuid::from_u128(9),
    });
    assert_eq!(declined["source"], source);
    assert!(tell(&ids[1]).await, "a declined one gives its story free");
}
