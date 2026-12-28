// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a source over answers in the form of Matomo's public documentation, sums the visits
//! log of a day by entry page, referrer type and host with goals and revenue, and says what a refused token, a site
//! the token may no longer view, a visits log that is off and a busy instance mean.

use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_site_source_matomo::{
    BAD_ADDRESS, KEY_REFUSED, LOG_OFF, Matomo, MatomoSource, PLUGIN_ID, SITE_GONE,
};
use ever_pinler_site_source_api::testing::conformance::{self, Bench};
use ever_pinler_site_source_api::testing::plugin::{handle, source_of};
use ever_pinler_site_source_api::{Day, Money, SiteSource, VisitDayAsk, VisitRow};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use time::macros::date;

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const KEY: &str = "made-up-token";
const CLOUD: &str = "https://example.matomo.cloud";
const SHOP: &str = "1";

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

fn host_of(key: &str, client: &Arc<Recorded>) -> HostHandle {
    let account = [("baseUrl", CLOUD), ("tokenAuth", key)];
    handle(&Matomo, &account, client.clone(), TEST_NOW)
}

/// The source of a cloud account with this token, built as the host builds it.
fn registered(key: &str, client: &Arc<Recorded>) -> Arc<dyn SiteSource> {
    source_of(&Matomo, host_of(key, client))
}

fn euros(micros: i64) -> Money {
    Money {
        micros,
        currency: "EUR".to_owned(),
    }
}

type Seen<'a> = (&'a str, Option<&'a str>, Option<&'a str>, Option<u64>);

fn seen(rows: &[VisitRow]) -> Vec<Seen<'_>> {
    rows.iter()
        .map(|row| {
            let channel = row.channel.as_deref();
            (
                row.page.as_str(),
                channel,
                row.source.as_deref(),
                row.sessions,
            )
        })
        .collect()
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
    assert_eq!(registration_problems(&Matomo), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Matomo.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    let both = ["baseUrl", "tokenAuth"].into_iter().collect();
    assert!(manifest.credentials.is_complete(&both));
    let token_only = ["tokenAuth"].into_iter().collect();
    assert!(!manifest.credentials.is_complete(&token_only));
}

#[tokio::test]
async fn every_site_with_a_web_address_is_a_property() {
    let client = recorded();
    let sites = registered(KEY, &client)
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    let ids: Vec<&str> = sites.iter().map(|site| site.id.as_str()).collect();
    assert_eq!(ids, ["1", "2"]);
    assert_eq!(sites[0].label, "Shop");
    assert_eq!(sites[0].scope.value, "www.example.com");
    assert_eq!(sites[1].label, "blog.example.org", "a site without a name");
    let asked = client.asked();
    assert_eq!(asked.len(), 1);
    let body = String::from_utf8_lossy(&asked[0].body.0).into_owned();
    assert_eq!(body, format!("token_auth={KEY}"));
    assert!(
        !asked[0].url.as_str().contains(KEY),
        "the token stays out of the address"
    );
    assert!(!asked[0].options.private_network);
}

#[tokio::test]
async fn the_visits_of_a_day_count_goals_and_revenue_by_entry_page_and_referrer() {
    let client = recorded();
    let page = registered(KEY, &client)
        .visit_day(&call(), visits_of(SHOP, settled_day()))
        .await
        .expect("a page");
    assert!(page.settled);
    assert!(!page.cut);
    assert_eq!(page.next, None);
    let expected = [
        (
            "/pricing",
            Some("Search Engines"),
            Some("google.com"),
            Some(2),
        ),
        ("/", Some("AI Assistants"), Some("chatgpt.com"), Some(1)),
        ("/", Some("Direct Entry"), None, Some(1)),
        (
            "/blog/shoes",
            Some("Search Engines"),
            Some("duckduckgo"),
            Some(1),
        ),
    ];
    assert_eq!(seen(&page.rows), expected);
    let goals: Vec<Option<u64>> = page.rows.iter().map(|row| row.key_events).collect();
    assert_eq!(goals, [Some(1), Some(0), Some(2), Some(0)]);
    assert_eq!(page.rows[0].revenue, Some(euros(12_500_000)));
    assert_eq!(page.rows[2].revenue, Some(euros(30_000_000)));
    assert!(page.rows.iter().all(|row| row.users.is_none()));
    assert_eq!(
        client.asked().len(),
        2,
        "the visits and the currency of the site"
    );
}

#[tokio::test]
async fn a_busy_day_comes_a_page_of_visits_at_a_time() {
    let client = recorded();
    let source = MatomoSource::new(host_of(KEY, &client)).with_page(3);
    let first = source
        .visit_day(&call(), visits_of(SHOP, settled_day()))
        .await
        .expect("the first page");
    assert_eq!(first.next.as_deref(), Some("offset:3"));
    assert_eq!(first.rows.len(), 2);
    let ask = VisitDayAsk {
        page_token: first.next,
        ..visits_of(SHOP, settled_day())
    };
    let second = source
        .visit_day(&call(), ask)
        .await
        .expect("the second page");
    assert_eq!(second.next, None);
    let sessions: u64 = [&first.rows, &second.rows]
        .into_iter()
        .flatten()
        .filter_map(|row| row.sessions)
        .sum();
    assert_eq!(sessions, 5, "every visit of the day once");
}

#[tokio::test]
async fn yesterday_may_still_change() {
    let client = recorded();
    let page = registered(KEY, &client)
        .visit_day(&call(), visits_of(SHOP, Day(date!(2026 - 03 - 01))))
        .await
        .expect("a page");
    assert!(!page.settled);
    let expected = [(
        "/blog/shoes",
        Some("Websites"),
        Some("news.example.org"),
        Some(1),
    )];
    assert_eq!(seen(&page.rows), expected);
    assert_eq!(
        page.rows[0].revenue, None,
        "no revenue, so no currency asked"
    );
    assert_eq!(client.asked().len(), 1);
}

#[tokio::test]
async fn a_property_this_source_did_not_give_is_refused_before_any_call() {
    let client = recorded();
    let refused = registered(KEY, &client)
        .visit_day(&call(), visits_of("1&idSite=all", settled_day()))
        .await
        .expect_err("refused");
    assert_eq!(refused.code, "unknown_property");
    assert_eq!(client.asked().len(), 0);
}

#[tokio::test]
async fn a_site_the_token_may_no_longer_view_and_a_log_that_is_off_are_told() {
    for (site, sentence) in [("4", SITE_GONE), ("5", LOG_OFF)] {
        let refused = registered(KEY, &recorded())
            .visit_day(&call(), visits_of(site, settled_day()))
            .await
            .expect_err("refused");
        assert_eq!(refused.kind, Failure::Permanent, "{site}");
        assert_eq!(refused.person.as_deref(), Some(sentence), "{site}");
    }
}

#[tokio::test]
async fn an_own_instance_is_asked_at_its_address_inside_the_private_network() {
    let client = recorded();
    let account = [
        ("baseUrl", "https://matomo.example.com/matomo/"),
        ("tokenAuth", KEY),
    ];
    let host = handle(&Matomo, &account, client.clone(), TEST_NOW);
    let sites = source_of(&Matomo, host)
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].scope.value, "docs.example.com");
    let asked = client.asked();
    assert!(
        asked[0]
            .url
            .as_str()
            .starts_with("https://matomo.example.com/matomo/index.php?module=API")
    );
    assert!(asked.iter().all(|request| request.options.private_network));
}

#[tokio::test]
async fn an_account_without_a_web_address_is_not_enough() {
    for address in ["matomo.example.com", ""] {
        let account = [("baseUrl", address), ("tokenAuth", KEY)];
        let host = handle(&Matomo, &account, recorded(), TEST_NOW);
        let refused = Matomo.configured(&host).expect_err("refused");
        assert_eq!(refused.person.as_deref(), Some(BAD_ADDRESS), "{address:?}");
        let configured = source_of(&Matomo, host)
            .configured(&call(), Nothing {})
            .await;
        assert_eq!(configured, Ok(false), "{address:?}");
    }
}

#[tokio::test]
async fn a_refused_token_stops_the_account_with_its_sentence() {
    let client = recorded();
    let refused = registered("revoked-token", &client)
        .properties(&call(), Nothing {})
        .await
        .expect_err("refused");
    assert_eq!(refused.kind, Failure::Halt);
    assert_eq!(refused.code, "account_refused");
    assert_eq!(refused.person.as_deref(), Some(KEY_REFUSED));
    let verified = Matomo
        .verify(host_of("revoked-token", &client))
        .await
        .expect("an answer");
    let expected = Verified::Refused {
        sentence: KEY_REFUSED.to_owned(),
    };
    assert_eq!(verified, expected);
}

#[tokio::test]
async fn a_working_token_is_told_with_the_number_of_its_sites() {
    let verified = Matomo
        .verify(host_of(KEY, &recorded()))
        .await
        .expect("an answer");
    let note = Some("The token may view 2 sites at Matomo.".to_owned());
    assert_eq!(verified, Verified::Works { note });
}

#[tokio::test]
async fn a_busy_instance_is_asked_again_after_the_wait_it_gives() {
    let busy = registered("busy-token", &recorded())
        .visit_day(&call(), visits_of(SHOP, settled_day()))
        .await
        .expect_err("busy");
    assert_eq!(busy.kind, Failure::Retry);
    assert_eq!(busy.wait_seconds, Some(120));
}

#[tokio::test]
async fn without_the_grant_it_stops_and_says_what_is_missing() {
    let host = HostHandle::builder(PLUGIN_ID, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials([("baseUrl", CLOUD), ("tokenAuth", KEY)])
        .build();
    let refused = Matomo.verify(host).await.expect_err("no client");
    assert_eq!(refused.code, "not_granted");
    assert!(refused.log.contains("net.http"), "{}", refused.log);
}
