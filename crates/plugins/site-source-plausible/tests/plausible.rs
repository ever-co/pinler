// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a source over answers in the form of Plausible's public documentation, and says what
//! a refused key, a plan without the Stats API and a busy service mean.

use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_site_source_plausible::{
    BAD_ADDRESS, KEY_REFUSED, PLAN_REFUSED, PLUGIN_ID, Plausible, PlausibleSource,
};
use ever_pinler_site_source_api::testing::conformance::{self, Bench};
use ever_pinler_site_source_api::testing::plugin::{handle, source_of};
use ever_pinler_site_source_api::{Day, SITE_NOT_SUPPORTED, SiteSource, VisitDayAsk};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use time::macros::date;

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const KEY: &str = "made-up-key";
const SITE: &str = "example.com";

fn recorded() -> Arc<Recorded> {
    Arc::new(Recorded::from_files(&[EXCHANGES]))
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn settled_day() -> Day {
    Day(date!(2026 - 02 - 20))
}

fn visits_of(day: Day) -> VisitDayAsk {
    VisitDayAsk {
        property: SITE.to_owned(),
        day,
        page_token: None,
        site: None,
    }
}

/// The source of a cloud account with this key, built as the host builds it.
fn registered(key: &str, client: &Arc<Recorded>) -> Arc<dyn SiteSource> {
    let host = handle(&Plausible, &[("apiKey", key)], client.clone(), TEST_NOW);
    source_of(&Plausible, host)
}

struct Cloud(Arc<dyn SiteSource>);

impl Bench for Cloud {
    fn source(&self) -> Arc<dyn SiteSource> {
        Arc::clone(&self.0)
    }

    fn property(&self) -> String {
        SITE.to_owned()
    }

    fn day(&self) -> Day {
        settled_day()
    }

    fn address(&self) -> Option<String> {
        None
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_source_over_pages_of_two_rows() {
    let host = handle(&Plausible, &[("apiKey", KEY)], recorded(), TEST_NOW);
    let source = PlausibleSource::new(host).with_page(2);
    conformance::source(&Cloud(Arc::new(source))).await;
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&Plausible), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Plausible.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    assert!(
        manifest
            .credentials
            .is_complete(&["apiKey"].into_iter().collect())
    );
    assert!(
        !manifest
            .credentials
            .is_complete(&["baseUrl"].into_iter().collect())
    );
}

#[tokio::test]
async fn it_lists_every_site_the_key_reads_once_asking_with_the_key() {
    let client = recorded();
    let source = registered(KEY, &client);
    let sites = source
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    let ids: Vec<&str> = sites.iter().map(|site| site.id.as_str()).collect();
    assert_eq!(ids, ["example.com", "Shop.Example.com", "blog.example.org"]);
    assert_eq!(sites[1].scope.value, "shop.example.com");
    let asked = client.asked();
    assert_eq!(asked.len(), 2);
    assert_eq!(
        asked[0].url.as_str(),
        "https://plausible.io/api/v1/sites?limit=100"
    );
    let key = ("authorization".to_owned(), format!("Bearer {KEY}"));
    assert!(asked.iter().all(|request| request.headers.contains(&key)));
    assert!(asked.iter().all(|request| !request.options.private_network));
}

#[tokio::test]
async fn the_visits_of_a_day_name_the_host_they_came_from() {
    let client = recorded();
    let host = handle(&Plausible, &[("apiKey", KEY)], client, TEST_NOW);
    let source = PlausibleSource::new(host).with_page(2);
    let second = VisitDayAsk {
        page_token: Some("offset:2".to_owned()),
        ..visits_of(settled_day())
    };
    let page = source.visit_day(&call(), second).await.expect("a page");
    assert_eq!(page.next.as_deref(), Some("offset:4"));
    assert!(page.settled);
    let sources: Vec<Option<&str>> = page.rows.iter().map(|row| row.source.as_deref()).collect();
    assert_eq!(sources, [Some("chatgpt.com"), Some("news.example.org")]);
    assert_eq!(page.rows[0].sessions, Some(6));
    assert_eq!(page.rows[0].key_events, None);
    let first = source
        .visit_day(&call(), visits_of(settled_day()))
        .await
        .expect("a page");
    assert_eq!(first.rows[1].source, None);
    assert_eq!(first.rows[1].channel.as_deref(), Some("Direct"));
}

#[tokio::test]
async fn yesterday_may_still_change() {
    let source = registered(KEY, &recorded());
    let yesterday = Day(date!(2026 - 03 - 01));
    let page = source
        .visit_day(&call(), visits_of(yesterday))
        .await
        .expect("a page");
    assert!(!page.settled);
    assert_eq!(page.next, None);
    assert_eq!(page.rows.len(), 1);
}

#[tokio::test]
async fn an_own_instance_is_asked_at_its_address_inside_the_private_network() {
    let client = recorded();
    let account = [("apiKey", KEY), ("baseUrl", "https://stats.example.com/")];
    let host = handle(&Plausible, &account, client.clone(), TEST_NOW);
    let source = source_of(&Plausible, host);
    let sites = source
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    assert_eq!(sites.len(), 1);
    let asked = client.asked();
    assert_eq!(
        asked[0].url.as_str(),
        "https://stats.example.com/api/v1/sites?limit=100"
    );
    assert!(asked[0].options.private_network);
}

#[tokio::test]
async fn an_instance_address_that_is_no_web_address_is_not_enough() {
    let account = [("apiKey", KEY), ("baseUrl", "stats.example.com")];
    let host = handle(&Plausible, &account, recorded(), TEST_NOW);
    let refused = Plausible.configured(&host).expect_err("refused");
    assert_eq!(refused.person.as_deref(), Some(BAD_ADDRESS));
    let source = source_of(&Plausible, host);
    let configured = source.configured(&call(), Nothing {}).await;
    assert_eq!(configured, Ok(false));
}

#[tokio::test]
async fn a_refused_key_or_plan_stops_the_account_with_its_sentence() {
    for (key, sentence) in [("revoked-key", KEY_REFUSED), ("plan-key", PLAN_REFUSED)] {
        let client = recorded();
        let source = registered(key, &client);
        let refused = source
            .properties(&call(), Nothing {})
            .await
            .expect_err("refused");
        assert_eq!(refused.kind, Failure::Halt, "{key}");
        assert_eq!(refused.code, "account_refused", "{key}");
        assert_eq!(refused.person.as_deref(), Some(sentence), "{key}");
        let host = handle(&Plausible, &[("apiKey", key)], client, TEST_NOW);
        let verified = Plausible.verify(host).await.expect("an answer");
        let expected = Verified::Refused {
            sentence: sentence.to_owned(),
        };
        assert_eq!(verified, expected, "{key}");
    }
}

#[tokio::test]
async fn a_working_key_is_told_with_the_number_of_its_sites() {
    let host = handle(&Plausible, &[("apiKey", KEY)], recorded(), TEST_NOW);
    let verified = Plausible.verify(host).await.expect("an answer");
    let note = Some("The key reads 3 sites at Plausible.".to_owned());
    assert_eq!(verified, Verified::Works { note });
}

#[tokio::test]
async fn a_busy_service_is_asked_again_after_the_wait_it_gives() {
    let source = registered("busy-key", &recorded());
    let busy = source
        .visit_day(&call(), visits_of(settled_day()))
        .await
        .expect_err("busy");
    assert_eq!(busy.kind, Failure::Retry);
    assert_eq!(busy.wait_seconds, Some(120));
}

#[tokio::test]
async fn without_the_grant_it_stops_and_says_what_is_missing() {
    let host = HostHandle::builder(PLUGIN_ID, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials([("apiKey", KEY)])
        .build();
    let refused = Plausible.verify(host).await.expect_err("no client");
    assert_eq!(refused.code, "not_granted");
    assert!(refused.log.contains("net.http"), "{}", refused.log);
}

#[tokio::test]
async fn a_part_of_a_site_is_refused_before_any_call() {
    let client = recorded();
    let ask = VisitDayAsk {
        site: Some("part.of.example.com".to_owned()),
        ..visits_of(settled_day())
    };
    let refused = registered(KEY, &client).visit_day(&call(), ask).await;
    assert_eq!(refused.expect_err("refused").code, SITE_NOT_SUPPORTED);
    assert_eq!(client.asked().len(), 0);
}
