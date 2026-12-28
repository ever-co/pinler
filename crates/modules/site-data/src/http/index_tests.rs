// SPDX-License-Identifier: Apache-2.0
//! Index checks within the quota of the made-up source (2,000 a day, 600 a minute), what is kept of an answer, the
//! event of a page that left the index, and the order of the own checks.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::{Job, JobHandler as _};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_site_source_api::fake::FakeSource;
use ever_pinler_site_source_api::{Inspection, NO_VERDICT};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::Duration;
use time::macros::datetime;

use super::opportunity_tests::{GUIDE, filled_with};
use super::tests::{COVERING, SOURCE, Server, sample_server, server_offering};
use crate::SiteDataModule;
use crate::index::{InspectPages, plan_own};
use crate::store::connections::connections_of;
use crate::store::index::LEFT_INDEX;
use crate::tables::kinds::{AskedBy, IndexState};
use crate::tables::work::index_state;

const SHOES: &str = "https://example.com/shoes";

struct Bench {
    server: Server,
    fake: FakeSource,
}

impl Bench {
    async fn new() -> Self {
        let fake = FakeSource::sample().expect("the sample");
        let server = server_offering(fake.clone(), None, |host| host).await;
        let (status, made) = server.connect(SOURCE, COVERING).await;
        assert_eq!(status, StatusCode::OK, "{made}");
        Self { server, fake }
    }

    fn cx(&self) -> ModuleContext {
        self.server.host.context(&SiteDataModule)
    }

    async fn inspect(&self, addresses: &[String]) -> (StatusCode, Value) {
        let body = json!({ "addresses": addresses });
        self.server
            .send(Method::POST, "/index/inspections", Some(body))
            .await
    }

    /// Runs the index job once, as the worker would at the clock's time.
    async fn run(&self) {
        let jobs = self.server.host.jobs();
        let job: &Job = jobs
            .iter()
            .rev()
            .find(|job| job.kind.as_str() == "inspect")
            .expect("an index job");
        InspectPages.run(&self.cx(), job).await.expect("a run");
    }

    fn inspected(&self) -> usize {
        self.fake
            .asked()
            .iter()
            .filter(|line| line.starts_with("inspect "))
            .count()
    }

    async fn states(&self, query: &str) -> Value {
        let (status, listed) = self
            .server
            .send(Method::GET, &format!("/index{query}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed
    }

    /// How many pages were told of as gone from the index.
    fn left(&self) -> usize {
        let events = self.server.host.events();
        let left = events
            .iter()
            .filter(|event| event.event_type.as_str() == "site-data.page.left-index.v1");
        left.count()
    }

    /// Plans the module's own checks of a day.
    async fn plan(&self) -> Vec<String> {
        let app = self.server.database.app().await;
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        let connections = connections_of(&txn, self.server.project).await;
        let connection = connections.expect("read").remove(0);
        let chosen = plan_own(&self.cx(), &txn, &connection, 2_000).await;
        txn.commit().await.expect("kept");
        chosen.expect("planned")
    }

    fn advance(&self, by: Duration) {
        self.server.host.clock().advance(by);
    }
}

fn pages(from: usize, count: usize) -> Vec<String> {
    (from..from + count)
        .map(|one| format!("https://example.com/p/{one}"))
        .collect()
}

#[tokio::test]
async fn asks_past_the_day_wait_for_the_next_day_and_each_minute_takes_six_hundred() {
    let bench = Bench::new().await;
    for call in 0..20 {
        let (status, answer) = bench.inspect(&pages(call * 100, 100)).await;
        assert_eq!(
            (status, &answer["nextDay"]),
            (StatusCode::OK, &json!([])),
            "{answer}"
        );
    }
    let (status, last) = bench.inspect(&pages(2_000, 100)).await;
    assert_eq!(status, StatusCode::OK, "{last}");
    assert_eq!(last["nextDay"].as_array().map(Vec::len), Some(100));
    let message = "Today's inspections are used; 100 pages are checked tomorrow.";
    assert_eq!(last["message"], message);
    assert_eq!(last["pages"][0]["waitsUntil"], "2026-03-03T00:00:00Z");

    let mut counts = Vec::new();
    for _ in 0..5 {
        bench.run().await;
        counts.push(bench.inspected());
        bench.advance(Duration::minutes(1));
    }
    assert_eq!(
        counts,
        [600, 1_200, 1_800, 2_000, 2_000],
        "the minute, then the day"
    );
    let quota = bench.states("?state=waiting").await;
    assert_eq!(quota["total"], 100);
    let expected =
        json!({ "perDay": 2_000, "used": 2_000, "usedByPeople": 2_000, "keptForPeople": 400 });
    assert_eq!(quota["quota"], expected);

    bench.advance(Duration::hours(15));
    bench.run().await;
    assert_eq!(bench.inspected(), 2_100, "the rest on the next day");
}

#[tokio::test]
async fn an_answer_keeps_only_report_links_of_search_console_and_a_page_that_leaves_sends_one_event()
 {
    let bench = Bench::new().await;
    let asked = [SHOES.to_owned(), GUIDE.to_owned()];
    bench.inspect(&asked).await;
    bench.run().await;
    let listed = bench.states("").await;
    let first = &listed["states"][0];
    assert_eq!(
        (&first["page"], &first["state"]),
        (&json!(GUIDE), &json!("not_indexed"))
    );
    let shoes = &listed["states"][1];
    assert_eq!(
        (&shoes["state"], &shoes["verdict"]),
        (&json!("indexed"), &json!("PASS"))
    );
    assert_eq!(
        shoes["reportLink"],
        Value::Null,
        "a link off search.google.com is dropped"
    );

    let gone = Inspection {
        indexed: false,
        verdict: "NEUTRAL".to_owned(),
        coverage: Some("Crawled - currently not indexed".to_owned()),
        last_crawl_at: None,
        report_link: Some("https://search.google.com/search-console/inspect?id=1".to_owned()),
    };
    bench.fake.set_inspection(SHOES, gone);
    for _ in 0..2 {
        bench.advance(Duration::minutes(1));
        bench.inspect(&[SHOES.to_owned()]).await;
        bench.run().await;
    }
    let events = bench.server.host.events();
    let left: Vec<&Value> = events
        .iter()
        .filter(|event| event.event_type.as_str() == "site-data.page.left-index.v1")
        .map(|event| &event.data)
        .collect();
    assert_eq!(left.len(), 1, "once per page that left");
    assert_eq!(left[0]["verdict"], "NEUTRAL");
    let listed = bench.states("?state=not_indexed").await;
    let shoes = listed["states"]
        .as_array()
        .and_then(|all| all.iter().find(|one| one["page"] == SHOES));
    let shoes = shoes.expect("the page");
    let link = "https://search.google.com/search-console/inspect?id=1";
    assert_eq!(
        (&shoes["reportLink"], &shoes["reason"]),
        (&json!(link), &Value::Null)
    );
}

fn inspection(verdict: &str) -> Inspection {
    Inspection {
        indexed: false,
        verdict: verdict.to_owned(),
        coverage: None,
        last_crawl_at: None,
        report_link: None,
    }
}

#[tokio::test]
async fn an_answer_without_a_verdict_leaves_a_page_as_it_was() {
    let bench = Bench::new().await;
    let shoes = [SHOES.to_owned()];
    bench.inspect(&shoes).await;
    bench.run().await;
    bench.fake.set_inspection(SHOES, inspection(NO_VERDICT));
    bench.advance(Duration::minutes(1));
    bench.inspect(&shoes).await;
    bench.run().await;
    let listed = bench.states("").await;
    let page = &listed["states"][0];
    let sentence = "The source did not say whether this page is in the index.";
    assert_eq!(
        (&page["state"], &page["verdict"], &page["reason"]),
        (&json!("indexed"), &json!("PASS"), &json!(sentence))
    );
    assert_eq!(bench.left(), 0, "nobody is told that the page is gone");
}

#[tokio::test]
async fn a_page_without_a_verdict_five_times_is_asked_again_a_week_later() {
    let bench = Bench::new().await;
    let (shoes, new) = (SHOES.to_owned(), "https://example.com/new".to_owned());
    bench.inspect(std::slice::from_ref(&shoes)).await;
    bench.run().await;
    let asked = [shoes, new.clone()];
    for page in &asked {
        bench.fake.set_inspection(page, inspection(NO_VERDICT));
    }
    bench.advance(Duration::minutes(1));
    bench.inspect(&asked).await;
    for _ in 0..6 {
        bench.run().await;
        bench.advance(Duration::minutes(15));
    }
    assert_eq!(bench.inspected(), 1 + 5 + 5);
    let listed = bench.states("").await;
    let state_of = |listed: &Value, page: &str| {
        let states = listed["states"].as_array().expect("a list");
        let found = states.iter().find(|one| one["page"] == page);
        found.expect("the page")["state"].clone()
    };
    assert_eq!(state_of(&listed, SHOES), "indexed", "what was known");
    assert_eq!(state_of(&listed, &new), "failed", "nothing was known");

    bench.fake.set_inspection(SHOES, inspection("NEUTRAL"));
    bench.advance(Duration::days(8));
    let chosen = bench.plan().await;
    assert!(asked.iter().all(|page| chosen.contains(page)), "{chosen:?}");
    bench.run().await;
    assert_eq!(bench.left(), 1, "it left the index in between");
}

#[tokio::test]
async fn wrong_asks_are_refused_and_a_project_without_an_index_source_is_told_so() {
    let bench = Bench::new().await;
    let off = ["https://shop.example.org/".to_owned()];
    let (status, refused) = bench.inspect(&off).await;
    let sentence = "The connected Search Console property sc-domain:example.com does not cover https://shop.example.org/.";
    assert_eq!(
        (status, &refused["message"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!(sentence))
    );
    let (status, _) = bench.inspect(&pages(0, 101)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = bench
        .server
        .send(Method::GET, "/index?state=lost", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let without = sample_server().await;
    let (status, answer) = without.send(Method::GET, "/index", None).await;
    let sentence = "Connect Search Console with a property, then check again.";
    assert_eq!(
        (status, &answer["message"]),
        (StatusCode::CONFLICT, &json!(sentence))
    );
}

/// Stores the state of a page as a check of `days_ago` days found it.
async fn checked(
    txn: &TenantTxn,
    server: &Server,
    connection: Uuid,
    page: &str,
    state: IndexState,
    left: bool,
    days_ago: i64,
) {
    let at = TEST_NOW - Duration::days(days_ago);
    index_state::ActiveModel {
        id: Set(SystemIds.next()),
        project_id: Set(server.project),
        connection_id: Set(connection),
        page: Set(page.to_owned()),
        state: Set(state),
        verdict: Set(None),
        coverage: Set(None),
        last_crawl_at: Set(None),
        report_link: Set(None),
        checked_at: Set(Some(at)),
        next_check_at: Set(None),
        asked_by: Set(AskedBy::Schedule),
        reason: Set(left.then(|| LEFT_INDEX.to_owned())),
        attempts: Set(0),
        workspace_id: Set(two_workspaces()[0].id.uuid()),
        created_at: Set(at),
        updated_at: Set(at),
    }
    .insert(txn.conn())
    .await
    .expect("a state");
}

#[tokio::test]
async fn the_own_checks_follow_the_order_of_the_plan_once_a_week() {
    let server = filled_with(sample_server().await).await;
    let workspace = two_workspaces()[0].id;
    let app = server.database.app().await;
    let txn = app
        .tenant_txn(&TenantScope::for_workspace(workspace))
        .await
        .expect("a transaction");
    let connection = connections_of(&txn, server.project)
        .await
        .expect("read")
        .remove(0);
    let (sale, old) = ("https://example.com/sale", "https://example.com/old");
    let boots = "https://example.com/boots";
    checked(
        &txn,
        &server,
        connection.id,
        GUIDE,
        IndexState::NotIndexed,
        false,
        8,
    )
    .await;
    checked(
        &txn,
        &server,
        connection.id,
        old,
        IndexState::NotIndexed,
        true,
        9,
    )
    .await;
    checked(
        &txn,
        &server,
        connection.id,
        sale,
        IndexState::Indexed,
        false,
        3,
    )
    .await;
    checked(
        &txn,
        &server,
        connection.id,
        boots,
        IndexState::NotIndexed,
        false,
        2,
    )
    .await;
    let cx = server.host.context(&SiteDataModule);
    let chosen = plan_own(&cx, &txn, &connection, 2_000)
        .await
        .expect("planned");
    txn.commit().await.expect("kept");
    let expected = [old, GUIDE, SHOES];
    assert_eq!(
        chosen, expected,
        "left, not indexed, lost clicks, most clicks; none seen in 7 days"
    );
    let jobs = server.host.jobs();
    assert!(jobs.iter().any(|job| job.kind.as_str() == "inspect"));
}

#[tokio::test]
async fn a_day_of_own_checks_leaves_a_fifth_to_people_until_the_evening() {
    let bench = Bench::new().await;
    let cx = bench.cx();
    let workspace = two_workspaces()[0].id;
    let app = bench.server.database.app().await;
    let txn = app
        .tenant_txn(&TenantScope::for_workspace(workspace))
        .await
        .expect("a transaction");
    let connection = connections_of(&txn, bench.server.project)
        .await
        .expect("read")
        .remove(0);
    let own = pages(0, 2_000);
    let asked = crate::store::index::Asked {
        connection: &connection,
        pages: &own,
        by: AskedBy::Schedule,
        at: TEST_NOW,
    };
    crate::store::index::ask(&txn, cx.ids(), asked, TEST_NOW)
        .await
        .expect("queued");
    cx.jobs()
        .add(&txn, crate::index::inspect_job(connection.id, TEST_NOW))
        .await
        .expect("a job");
    txn.commit().await.expect("kept");
    for _ in 0..4 {
        bench.run().await;
        bench.advance(Duration::minutes(1));
    }
    assert_eq!(bench.inspected(), 1_600, "a fifth kept");
    let (_, answer) = bench.inspect(&pages(5_000, 100)).await;
    assert_eq!(
        answer["nextDay"],
        json!([]),
        "people still have their fifth"
    );
    bench.run().await;
    assert_eq!(bench.inspected(), 1_700, "people first");
    let evening = datetime!(2026-03-02 18:00 UTC) - TEST_NOW - Duration::minutes(4);
    bench.advance(evening);
    bench.run().await;
    assert_eq!(bench.inspected(), 2_000, "the rest after 18:00");
}
