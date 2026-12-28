// SPDX-License-Identifier: Apache-2.0
//! The fake keeps the rules of a source, and does what a test asks of it.

use std::sync::Arc;

use ever_pinler_core::contract::{Call, Failure};
use ever_pinler_site_source_api::fake::FakeSource;
use ever_pinler_site_source_api::testing::conformance::{self, Bench};
use ever_pinler_site_source_api::{
    Day, InspectAsk, SearchDayAsk, SearchType, SiteSource, VisitDayAsk,
};
use ever_pinler_test_utils::{call_in, two_workspaces};

const PROPERTY: &str = "sc-domain:example.com";

struct Sample(FakeSource);

impl Bench for Sample {
    fn source(&self) -> Arc<dyn SiteSource> {
        Arc::new(self.0.clone())
    }

    fn property(&self) -> String {
        PROPERTY.to_owned()
    }

    fn day(&self) -> Day {
        self.0.today().minus(10)
    }

    fn address(&self) -> Option<String> {
        Some("https://example.com/shoes".to_owned())
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn ask(day: Day) -> SearchDayAsk {
    SearchDayAsk {
        property: PROPERTY.to_owned(),
        day,
        search_type: SearchType::Web,
        page_token: None,
    }
}

#[tokio::test]
async fn the_fake_keeps_the_rules_of_a_source() {
    conformance::source(&Sample(FakeSource::sample().expect("the sample"))).await;
}

#[tokio::test]
async fn recent_days_are_not_settled_and_old_or_dropped_days_are_empty() {
    let fake = FakeSource::sample().expect("the sample");
    let today = fake.today();
    let fresh = fake
        .search_day(&call(), ask(today.minus(2)))
        .await
        .expect("a page");
    assert!(!fresh.settled && !fresh.rows.is_empty());
    let settled = fake
        .search_day(&call(), ask(today.minus(9)))
        .await
        .expect("a page");
    assert!(settled.settled && !settled.rows.is_empty());
    let too_old = fake
        .search_day(&call(), ask(today.minus(481)))
        .await
        .expect("a page");
    assert_eq!(too_old.rows, Vec::new());
    let todays = fake.search_day(&call(), ask(today)).await.expect("a page");
    assert!(todays.rows.is_empty(), "today is not given yet");
    fake.drop_day(today.minus(9));
    let dropped = fake
        .search_day(&call(), ask(today.minus(9)))
        .await
        .expect("a page");
    assert_eq!(dropped.rows, Vec::new());
    fake.cut_day(today.minus(8));
    let cut = fake
        .search_day(&call(), ask(today.minus(8)))
        .await
        .expect("a page");
    assert!(cut.cut);
}

#[tokio::test]
async fn a_refused_account_halts_and_a_busy_service_asks_to_wait() {
    let fake = FakeSource::sample().expect("the sample");
    let day = fake.today().minus(5);
    fake.refuse(Some("The made-up service refused the key."));
    let refused = fake
        .search_day(&call(), ask(day))
        .await
        .expect_err("refused");
    assert_eq!(refused.kind, Failure::Halt);
    assert_eq!(
        refused.person.as_deref(),
        Some("The made-up service refused the key.")
    );
    fake.refuse(None);
    fake.set_busy(true);
    let visits = VisitDayAsk {
        property: PROPERTY.to_owned(),
        day,
        page_token: None,
        site: None,
    };
    let busy = fake.visit_day(&call(), visits).await.expect_err("busy");
    assert_eq!((busy.kind, busy.wait_seconds), (Failure::Retry, Some(60)));
    fake.set_busy(false);
    let asked = fake.asked();
    assert_eq!(asked.len(), 2);
    assert!(asked[0].starts_with("search-day "), "{asked:?}");
}

#[tokio::test]
async fn a_page_outside_the_property_is_refused_in_the_old_words() {
    let fake = FakeSource::sample().expect("the sample");
    let outside = InspectAsk {
        property: PROPERTY.to_owned(),
        address: "https://elsewhere.example.net/page".to_owned(),
    };
    let answer = fake.inspect(&call(), outside).await.expect("an answer");
    let refused = answer.expect_err("not covered");
    let sentence = "The connected property sc-domain:example.com does not cover https://elsewhere.example.net/page.";
    assert_eq!(refused.sentence, sentence);
    assert!(!refused.retry);
}
