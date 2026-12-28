// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a source over answers in the form of Umami's public documentation, splits the visits
//! of each entry page by the domain that referred them, and says what a refused key, an account that has to finish
//! its setup, a website the key may no longer read and too many calls mean.

use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_site_source_umami::{
    BAD_ADDRESS, KEY_REFUSED, PLUGIN_ID, SETUP_REFUSED, SITE_GONE, Umami,
};
use ever_pinler_site_source_api::testing::conformance::{self, Bench};
use ever_pinler_site_source_api::testing::plugin::{handle, source_of};
use ever_pinler_site_source_api::{Day, SiteSource, VisitDayAsk};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use time::macros::date;

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const KEY: &str = "made-up-key";
const SHOP: &str = "0b5d1f0e-8a52-4c1e-9a43-6f1e2c3d4b5a";
const GONE: &str = "5e0c7a1d-2b3f-4c5d-8e9f-0a1b2c3d4e5f";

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

fn visits_of(property: &str, day: Day) -> VisitDayAsk {
    VisitDayAsk {
        property: property.to_owned(),
        day,
        page_token: None,
        site: None,
    }
}

/// The source of a cloud account with this key, built as the host builds it.
fn registered(key: &str, client: &Arc<Recorded>) -> Arc<dyn SiteSource> {
    let host = handle(&Umami, &[("apiKey", key)], client.clone(), TEST_NOW);
    source_of(&Umami, host)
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
    assert_eq!(registration_problems(&Umami), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Umami.manifest();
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
async fn every_website_with_a_domain_is_a_property() {
    let client = recorded();
    let sites = registered(KEY, &client)
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    let ids: Vec<&str> = sites.iter().map(|site| site.id.as_str()).collect();
    assert_eq!(ids, [SHOP, "3a9f6c1b-7e2d-4f80-b1a2-c3d4e5f60718"]);
    assert_eq!(sites[0].label, "Shop");
    assert_eq!(sites[0].scope.value, "example.com");
    assert_eq!(
        sites[1].label, "blog.example.org",
        "a website without a name"
    );
    let asked = client.asked();
    assert_eq!(asked.len(), 1, "one page holds every website");
    let key = ("authorization".to_owned(), format!("Bearer {KEY}"));
    assert!(asked[0].headers.contains(&key));
    assert!(!asked[0].options.private_network);
}

#[tokio::test]
async fn the_visits_of_a_day_name_the_host_that_referred_them() {
    let client = recorded();
    let page = registered(KEY, &client)
        .visit_day(&call(), visits_of(SHOP, settled_day()))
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
        ("/", None, Some(12)),
        ("/pricing", None, Some(12)),
        ("/pricing", Some("chatgpt.com"), Some(6)),
        ("/blog/shoes", None, Some(5)),
        ("/pricing", Some("google.com"), Some(4)),
    ];
    assert_eq!(rows, expected);
    let sessions: u64 = page.rows.iter().filter_map(|row| row.sessions).sum();
    assert_eq!(sessions, 79, "every visit of the day once");
    assert!(page.rows.iter().all(|row| row.users.is_none()));
    assert_eq!(
        client.asked().len(),
        5,
        "the entry pages, the domains and one call for each of the three domains"
    );
}

#[tokio::test]
async fn yesterday_may_still_change() {
    let page = registered(KEY, &recorded())
        .visit_day(&call(), visits_of(SHOP, Day(date!(2026 - 03 - 01))))
        .await
        .expect("a page");
    assert!(!page.settled);
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].source, None);
}

#[tokio::test]
async fn a_property_this_source_did_not_give_is_refused_before_any_call() {
    let client = recorded();
    let refused = registered(KEY, &client)
        .visit_day(&call(), visits_of("../websites", settled_day()))
        .await
        .expect_err("refused");
    assert_eq!(refused.code, "unknown_property");
    assert_eq!(client.asked().len(), 0);
}

#[tokio::test]
async fn a_website_the_key_may_no_longer_read_is_told_apart_from_a_refused_key() {
    let client = recorded();
    let refused = registered(KEY, &client)
        .visit_day(&call(), visits_of(GONE, settled_day()))
        .await
        .expect_err("refused");
    assert_eq!(refused.kind, Failure::Permanent);
    assert_eq!(refused.code, "unknown_property");
    assert_eq!(refused.person.as_deref(), Some(SITE_GONE));
    let asked = client.asked();
    assert!(
        asked[1].url.path().ends_with("/websites"),
        "the key is asked again"
    );
}

#[tokio::test]
async fn an_own_instance_is_asked_under_its_api_inside_the_private_network() {
    let client = recorded();
    let account = [("apiKey", KEY), ("baseUrl", "https://umami.example.com/")];
    let host = handle(&Umami, &account, client.clone(), TEST_NOW);
    let sites = source_of(&Umami, host)
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].scope.value, "docs.example.com");
    let asked = client.asked();
    assert_eq!(
        asked[0].url.as_str(),
        "https://umami.example.com/api/websites?page=1&pageSize=100&includeTeams=true"
    );
    assert!(asked.iter().all(|request| request.options.private_network));
}

#[tokio::test]
async fn an_address_that_is_no_web_address_is_not_enough() {
    let account = [("apiKey", KEY), ("baseUrl", "umami.example.com")];
    let host = handle(&Umami, &account, recorded(), TEST_NOW);
    let refused = Umami.configured(&host).expect_err("refused");
    assert_eq!(refused.person.as_deref(), Some(BAD_ADDRESS));
    let configured = source_of(&Umami, host)
        .configured(&call(), Nothing {})
        .await;
    assert_eq!(configured, Ok(false));
}

#[tokio::test]
async fn a_refused_key_stops_the_account_with_its_sentence() {
    for (key, sentence) in [("revoked-key", KEY_REFUSED), ("setup-key", SETUP_REFUSED)] {
        let client = recorded();
        let refused = registered(key, &client)
            .properties(&call(), Nothing {})
            .await
            .expect_err("refused");
        assert_eq!(refused.kind, Failure::Halt, "{key}");
        assert_eq!(refused.code, "account_refused", "{key}");
        assert_eq!(refused.person.as_deref(), Some(sentence), "{key}");
        let host = handle(&Umami, &[("apiKey", key)], client, TEST_NOW);
        let verified = Umami.verify(host).await.expect("an answer");
        let expected = Verified::Refused {
            sentence: sentence.to_owned(),
        };
        assert_eq!(verified, expected, "{key}");
    }
}

#[tokio::test]
async fn a_working_key_is_told_with_the_number_of_its_sites() {
    let host = handle(&Umami, &[("apiKey", KEY)], recorded(), TEST_NOW);
    let verified = Umami.verify(host).await.expect("an answer");
    let note = Some("The key reads 2 sites at Umami.".to_owned());
    assert_eq!(verified, Verified::Works { note });
}

#[tokio::test]
async fn too_many_calls_are_asked_again_after_the_wait_umami_gives() {
    let busy = registered("busy-key", &recorded())
        .visit_day(&call(), visits_of(SHOP, settled_day()))
        .await
        .expect_err("busy");
    assert_eq!(busy.kind, Failure::Retry);
    assert_eq!(busy.wait_seconds, Some(20));
}

#[tokio::test]
async fn without_the_grant_it_stops_and_says_what_is_missing() {
    let host = HostHandle::builder(PLUGIN_ID, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials([("apiKey", KEY)])
        .build();
    let refused = Umami.verify(host).await.expect_err("no client");
    assert_eq!(refused.code, "not_granted");
    assert!(refused.log.contains("net.http"), "{}", refused.log);
}
