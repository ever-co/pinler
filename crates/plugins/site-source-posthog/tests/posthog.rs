// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a source over answers in the form of PostHog's public documentation, and says what a
//! refused key, a key without its scopes and a spent query budget mean.

use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_site_source_posthog::{
    BAD_ADDRESS, KEY_REFUSED, PLUGIN_ID, PostHog, SCOPE_REFUSED,
};
use ever_pinler_site_source_api::testing::conformance::{self, Bench};
use ever_pinler_site_source_api::testing::plugin::{handle, source_of};
use ever_pinler_site_source_api::{Day, SITE_NOT_SUPPORTED, SiteSource, VisitDayAsk};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use time::macros::date;

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const KEY: &str = "made-up-key";
const SHOP: &str = "7:example.com";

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
        property: SHOP.to_owned(),
        day,
        page_token: None,
        site: None,
    }
}

/// The source of a US cloud account with this key, built as the host builds it.
fn registered(key: &str, client: &Arc<Recorded>) -> Arc<dyn SiteSource> {
    let host = handle(&PostHog, &[("apiKey", key)], client.clone(), TEST_NOW);
    source_of(&PostHog, host)
}

struct Cloud(Arc<dyn SiteSource>);

impl Bench for Cloud {
    fn source(&self) -> Arc<dyn SiteSource> {
        Arc::clone(&self.0)
    }

    fn property(&self) -> String {
        SHOP.to_owned()
    }

    fn day(&self) -> Day {
        settled_day()
    }

    fn address(&self) -> Option<String> {
        None
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_source() {
    conformance::source(&Cloud(registered(KEY, &recorded()))).await;
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&PostHog), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = PostHog.manifest();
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
async fn every_site_of_every_project_is_a_property_once() {
    let client = recorded();
    let sites = registered(KEY, &client)
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    let ids: Vec<&str> = sites.iter().map(|site| site.id.as_str()).collect();
    assert_eq!(
        ids,
        ["7:example.com", "7:www.example.com", "9:blog.example.org"]
    );
    assert_eq!(sites[0].label, "Shop: example.com");
    assert_eq!(sites[2].scope.value, "blog.example.org");
    let asked = client.asked();
    assert_eq!(
        asked.len(),
        4,
        "two pages of projects and a question per project"
    );
    let key = ("authorization".to_owned(), format!("Bearer {KEY}"));
    assert!(asked.iter().all(|request| request.headers.contains(&key)));
    assert!(asked.iter().all(|request| !request.options.private_network));
}

#[tokio::test]
async fn the_sessions_of_a_day_name_the_host_they_came_from() {
    let page = registered(KEY, &recorded())
        .visit_day(&call(), visits_of(settled_day()))
        .await
        .expect("a page");
    assert!(page.settled);
    assert!(!page.cut);
    assert_eq!(page.next, None);
    let rows: Vec<(&str, Option<&str>, Option<u64>)> = page
        .rows
        .iter()
        .map(|row| (row.page.as_str(), row.source.as_deref(), row.sessions))
        .collect();
    let expected = [
        ("/", Some("google.com"), Some(40)),
        ("/pricing", None, Some(12)),
        ("/pricing", Some("chatgpt.com"), Some(6)),
        ("/blog/shoes", Some("news.example.org"), Some(5)),
    ];
    assert_eq!(rows, expected);
    assert!(page.rows.iter().all(|row| row.users.is_none()));
}

#[tokio::test]
async fn yesterday_may_still_change() {
    let page = registered(KEY, &recorded())
        .visit_day(&call(), visits_of(Day(date!(2026 - 03 - 01))))
        .await
        .expect("a page");
    assert!(!page.settled);
    assert_eq!(page.rows.len(), 1);
}

#[tokio::test]
async fn a_property_this_source_did_not_give_is_refused_before_any_call() {
    let client = recorded();
    let ask = VisitDayAsk {
        property: "7:example.com' OR 1=1".to_owned(),
        ..visits_of(settled_day())
    };
    let refused = registered(KEY, &client)
        .visit_day(&call(), ask)
        .await
        .expect_err("refused");
    assert_eq!(refused.code, "unknown_property");
    assert_eq!(client.asked().len(), 0);
}

#[tokio::test]
async fn an_own_instance_is_asked_at_its_address_inside_the_private_network() {
    let client = recorded();
    let account = [("apiKey", KEY), ("baseUrl", "https://posthog.example.com/")];
    let host = handle(&PostHog, &account, client.clone(), TEST_NOW);
    let sites = source_of(&PostHog, host)
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].id, "3:docs.example.com");
    let asked = client.asked();
    assert_eq!(
        asked[0].url.as_str(),
        "https://posthog.example.com/api/projects/?limit=100"
    );
    assert!(asked.iter().all(|request| request.options.private_network));
}

#[tokio::test]
async fn an_address_that_is_no_web_address_is_not_enough() {
    let account = [("apiKey", KEY), ("baseUrl", "eu.posthog.com")];
    let host = handle(&PostHog, &account, recorded(), TEST_NOW);
    let refused = PostHog.configured(&host).expect_err("refused");
    assert_eq!(refused.person.as_deref(), Some(BAD_ADDRESS));
    let configured = source_of(&PostHog, host)
        .configured(&call(), Nothing {})
        .await;
    assert_eq!(configured, Ok(false));
}

#[tokio::test]
async fn a_refused_key_stops_the_account_with_its_sentence() {
    for (key, sentence) in [("revoked-key", KEY_REFUSED), ("scope-key", SCOPE_REFUSED)] {
        let client = recorded();
        let refused = registered(key, &client)
            .properties(&call(), Nothing {})
            .await
            .expect_err("refused");
        assert_eq!(refused.kind, Failure::Halt, "{key}");
        assert_eq!(refused.code, "account_refused", "{key}");
        assert_eq!(refused.person.as_deref(), Some(sentence), "{key}");
        let host = handle(&PostHog, &[("apiKey", key)], client, TEST_NOW);
        let verified = PostHog.verify(host).await.expect("an answer");
        let expected = Verified::Refused {
            sentence: sentence.to_owned(),
        };
        assert_eq!(verified, expected, "{key}");
    }
}

#[tokio::test]
async fn a_working_key_is_told_with_the_number_of_its_sites() {
    let host = handle(&PostHog, &[("apiKey", KEY)], recorded(), TEST_NOW);
    let verified = PostHog.verify(host).await.expect("an answer");
    let note = Some("The key reads 3 sites at PostHog.".to_owned());
    assert_eq!(verified, Verified::Works { note });
}

#[tokio::test]
async fn a_spent_query_budget_is_asked_again_after_the_wait_it_gives() {
    let busy = registered("busy-key", &recorded())
        .visit_day(&call(), visits_of(settled_day()))
        .await
        .expect_err("busy");
    assert_eq!(busy.kind, Failure::Retry);
    assert_eq!(busy.wait_seconds, Some(30));
}

#[tokio::test]
async fn without_the_grant_it_stops_and_says_what_is_missing() {
    let host = HostHandle::builder(PLUGIN_ID, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials([("apiKey", KEY)])
        .build();
    let refused = PostHog.verify(host).await.expect_err("no client");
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
