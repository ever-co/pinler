// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a source over answers in the JSON form of Bing's public reference, gives the pages
//! of the top queries of a day with the totals of every query, and says what a refused key, a site the key may no
//! longer read and too many calls mean.

use std::sync::Arc;

use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_site_source_bing::{
    BAD_TOP, Bing, KEY_REFUSED, QUERIES_PER_PAGE, SITE_GONE,
};
use ever_pinler_site_source_api::testing::conformance::{self, Bench};
use ever_pinler_site_source_api::testing::plugin::{handle, source_of};
use ever_pinler_site_source_api::{
    ACCOUNT_REFUSED, Day, Device, SITE_NOT_SUPPORTED, SearchDayAsk, SearchRow, SearchTotalsAsk,
    SearchType, SiteSource,
};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use time::macros::date;

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const KEY: &str = "made-up-key";
const SITE: &str = "https://www.example.com/";
const SHOP: &str = "https://shop.example.com/";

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

fn rows_of(property: &str, page_token: Option<&str>) -> SearchDayAsk {
    SearchDayAsk {
        property: property.to_owned(),
        day: settled_day(),
        search_type: SearchType::Web,
        page_token: page_token.map(str::to_owned),
    }
}

/// The source of an account with these fields, built as the host builds it.
fn with_fields(fields: &[(&str, &str)], client: &Arc<Recorded>) -> Arc<dyn SiteSource> {
    let host = handle(&Bing, fields, client.clone(), TEST_NOW);
    source_of(&Bing, host)
}

fn registered(key: &str, client: &Arc<Recorded>) -> Arc<dyn SiteSource> {
    with_fields(&[("apiKey", key)], client)
}

fn queries_asked(client: &Recorded, method: &str) -> Vec<String> {
    client
        .asked()
        .iter()
        .filter(|request| request.url.path().ends_with(method))
        .filter_map(|request| {
            let pairs = request.url.query_pairs();
            pairs
                .into_iter()
                .find(|(name, _)| name == "query")
                .map(|(_, value)| value.into_owned())
        })
        .collect()
}

struct Account(Arc<dyn SiteSource>);

impl Bench for Account {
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
async fn it_keeps_the_rules_of_a_source() {
    conformance::source(&Account(registered(KEY, &recorded()))).await;
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&Bing), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Bing.manifest();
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
            .is_complete(&["topQueries"].into_iter().collect())
    );
}

#[tokio::test]
async fn every_verified_site_of_the_key_is_a_property_once() {
    let client = recorded();
    let sites = registered(KEY, &client)
        .properties(&call(), Nothing {})
        .await
        .expect("the sites");
    let ids: Vec<&str> = sites.iter().map(|site| site.id.as_str()).collect();
    assert_eq!(ids, [SITE, "https://blog.example.net"]);
    assert_eq!(sites[1].scope.value, "https://blog.example.net/");
    let asked = client.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].url.host_str(), Some("ssl.bing.com"));
    let key = asked[0]
        .url
        .query_pairs()
        .find(|(name, _)| name == "apikey");
    assert_eq!(
        key.map(|(_, value)| value.into_owned()).as_deref(),
        Some(KEY)
    );
}

#[tokio::test]
async fn the_rows_of_a_day_are_the_pages_of_its_top_queries() {
    let client = recorded();
    let page = registered(KEY, &client)
        .search_day(&call(), rows_of(SITE, None))
        .await
        .expect("a page");
    let seen: Vec<(&str, &str, u64, u64)> = page
        .rows
        .iter()
        .map(|row| {
            (
                row.query.as_str(),
                row.page.as_str(),
                row.clicks,
                row.impressions,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("city bikes", "https://www.example.com/city", 10, 200),
            ("city bikes", "https://www.example.com/", 2, 100),
            ("bike repair", "https://www.example.com/repair", 5, 120),
            ("folding bike", "https://www.example.com/folding", 0, 80),
        ]
    );
    let unsplit = |row: &SearchRow| row.country.is_empty() && row.device == Device::Unknown;
    assert!(page.rows.iter().all(unsplit));
    assert!((page.rows[3].position - 11.0).abs() < 1e-9);
    assert_eq!((page.next, page.cut, page.settled), (None, false, true));
    let quoted = ["\"city bikes\"", "\"bike repair\"", "\"folding bike\""];
    assert_eq!(queries_asked(&client, "GetQueryPageStats"), quoted);
}

#[tokio::test]
async fn a_day_with_more_queries_than_the_account_reads_is_cut() {
    let client = recorded();
    let fields = [("apiKey", KEY), ("topQueries", "2")];
    let page = with_fields(&fields, &client)
        .search_day(&call(), rows_of(SITE, None))
        .await
        .expect("a page");
    assert!(page.cut);
    assert!(page.rows.iter().all(|row| row.query != "folding bike"));
    let quoted = ["\"city bikes\"", "\"bike repair\""];
    assert_eq!(queries_asked(&client, "GetQueryPageStats"), quoted);
}

#[tokio::test]
async fn the_pages_of_many_queries_come_a_few_queries_at_a_time() {
    let client = recorded();
    let source = registered(KEY, &client);
    let first = source
        .search_day(&call(), rows_of(SHOP, None))
        .await
        .expect("the first page");
    assert_eq!(first.rows.len(), QUERIES_PER_PAGE);
    assert_eq!(first.rows[0].query, "shop query 01");
    let next = first.next.expect("a page after it");
    let last = source
        .search_day(&call(), rows_of(SHOP, Some(&next)))
        .await
        .expect("the last page");
    let queries: Vec<&str> = last.rows.iter().map(|row| row.query.as_str()).collect();
    assert_eq!(queries, ["shop query 21"]);
    assert_eq!(last.next, None);
    let refused = source
        .search_day(&call(), rows_of(SHOP, Some("offset:20")))
        .await
        .expect_err("refused");
    assert_eq!(refused.code, "unknown_page_token");
}

#[tokio::test]
async fn the_totals_count_every_query_at_the_position_of_the_listed_ones() {
    let ask = SearchTotalsAsk {
        property: SITE.to_owned(),
        first: Day(date!(2026 - 02 - 19)),
        last: Day(date!(2026 - 03 - 01)),
        search_type: SearchType::Web,
        site: None,
    };
    let totals = registered(KEY, &recorded())
        .search_totals(&call(), ask)
        .await
        .expect("the totals");
    let days: Vec<(Day, u64, u64)> = totals
        .iter()
        .map(|total| (total.day, total.clicks, total.impressions))
        .collect();
    let day = |date| Day(date);
    assert_eq!(
        days,
        [
            (day(date!(2026 - 02 - 19)), 20, 700),
            (day(date!(2026 - 02 - 20)), 25, 900),
        ],
        "a day without listed queries yet waits for them"
    );
    assert!((totals[1].position - 5.0).abs() < 1e-9);
    assert!(
        totals
            .iter()
            .all(|total| total.settled && total.country.is_empty())
    );
}

#[tokio::test]
async fn only_the_results_of_the_web_are_offered() {
    let source = registered(KEY, &recorded());
    let mut ask = rows_of(SITE, None);
    ask.search_type = SearchType::Image;
    let refused = source.search_day(&call(), ask).await.expect_err("refused");
    assert_eq!(refused.code, "not_offered");
}

#[tokio::test]
async fn a_refused_key_stops_the_account_with_a_sentence() {
    for key in ["revoked-key", "blocked-key"] {
        let client = recorded();
        let refused = registered(key, &client)
            .properties(&call(), Nothing {})
            .await
            .expect_err("refused");
        assert_eq!(refused.kind, Failure::Halt, "{key}");
        assert_eq!(refused.code, ACCOUNT_REFUSED, "{key}");
        assert_eq!(refused.person.as_deref(), Some(KEY_REFUSED), "{key}");
        let host = handle(&Bing, &[("apiKey", key)], client, TEST_NOW);
        let verified = Bing.verify(host).await.expect("an answer");
        let sentence = KEY_REFUSED.to_owned();
        assert_eq!(verified, Verified::Refused { sentence }, "{key}");
    }
    let host = handle(&Bing, &[("apiKey", KEY)], recorded(), TEST_NOW);
    let verified = Bing.verify(host).await.expect("an answer");
    let note = Some("The key reads 2 sites at Bing Webmaster Tools.".to_owned());
    assert_eq!(verified, Verified::Works { note });
}

#[tokio::test]
async fn a_site_the_key_may_no_longer_read_is_gone() {
    let refused = registered(KEY, &recorded())
        .search_day(&call(), rows_of("https://gone.example.com/", None))
        .await
        .expect_err("refused");
    assert_eq!(refused.kind, Failure::Permanent);
    assert_eq!(refused.person.as_deref(), Some(SITE_GONE));
}

#[tokio::test]
async fn too_many_calls_are_asked_again_after_a_minute() {
    let refused = registered("busy-key", &recorded())
        .search_day(&call(), rows_of(SITE, None))
        .await
        .expect_err("refused");
    assert_eq!(refused.kind, Failure::Retry);
    assert_eq!(refused.wait_seconds, Some(60));
}

#[tokio::test]
async fn a_number_of_top_queries_out_of_range_is_said_to_the_person() {
    let host = handle(
        &Bing,
        &[("apiKey", KEY), ("topQueries", "5000")],
        recorded(),
        TEST_NOW,
    );
    let refused = Bing.configured(&host).expect_err("refused");
    assert_eq!(refused.person.as_deref(), Some(BAD_TOP));
    let configured = source_of(&Bing, host).configured(&call(), Nothing {}).await;
    assert_eq!(configured, Ok(false));
}

#[tokio::test]
async fn the_totals_of_another_site_are_refused_before_any_call() {
    let client = recorded();
    let ask = SearchTotalsAsk {
        property: SITE.to_owned(),
        first: settled_day(),
        last: settled_day(),
        search_type: SearchType::Web,
        site: Some("part.of.example.com".to_owned()),
    };
    let refused = registered(KEY, &client).search_totals(&call(), ask).await;
    assert_eq!(refused.expect_err("refused").code, SITE_NOT_SUPPORTED);
    assert_eq!(client.asked().len(), 0);
}
