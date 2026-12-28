// SPDX-License-Identifier: Apache-2.0
//! Both suppliers as sources of the site's own data, over answers in the form of Google's public documentation: the
//! properties an account reads, the days of a property and the state of a page in the index.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, CallError, Failure, Nothing};
use ever_pinler_plugin_api::plugin::{Plugin as _, Verified};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_google::{Google, ROWS_PER_PAGE, VISITS_PER_PAGE};
use ever_pinler_site_source_api::testing::conformance::{self, Bench};
use ever_pinler_site_source_api::testing::plugin::{handle, source_of};
use ever_pinler_site_source_api::{
    ACCOUNT_REFUSED, Day, Device, InspectAsk, Inspection, InspectionRefused, SITE_NOT_SUPPORTED,
    SearchDayAsk, SearchDayPage, SearchTotalsAsk, SearchType, SiteSource, VisitDayAsk,
    VisitDayPage,
};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};
use time::macros::{date, datetime};

use crate::support::{answers, call, page, token, without_body};

const SEARCH_CONSOLE: &str = include_str!("../../fixtures/search-console.json");
const ANALYTICS: &str = include_str!("../../fixtures/analytics.json");
const DOMAIN: &str = "sc-domain:example.com";
/// A property of Google Analytics that measures one site.
const EXAMPLE: &str = "4242/example.com";
const LASTING: &str = "made-up-refresh";

fn recorded(google: Google) -> Arc<Recorded> {
    let file = match google {
        Google::SearchConsole => SEARCH_CONSOLE,
        Google::Analytics => ANALYTICS,
    };
    Arc::new(Recorded::from_files(&[file]))
}

/// The source of an account that has a sign-in and names no property, as it is right after a person signed in.
fn signed_in(google: Google, refresh: &str, client: &Arc<Recorded>) -> Arc<dyn SiteSource> {
    let account = [
        ("clientId", "made-up-client"),
        ("clientSecret", "made-up-secret"),
        ("refreshToken", refresh),
    ];
    let host = handle(&google, &account, Arc::clone(client) as _, TEST_NOW);
    source_of(&google, host)
}

fn settled_day() -> Day {
    Day(date!(2026 - 02 - 20))
}

fn addresses(client: &Recorded) -> Vec<String> {
    let asked = client.asked();
    asked.iter().map(|one| one.url.to_string()).collect()
}

fn sent(client: &Recorded, place: usize) -> Value {
    let asked = client.asked();
    serde_json::from_slice(&asked[place].body.0).expect("a body in JSON")
}

struct Account(Google, Arc<dyn SiteSource>);

impl Bench for Account {
    fn source(&self) -> Arc<dyn SiteSource> {
        Arc::clone(&self.1)
    }

    fn property(&self) -> String {
        let property = match self.0 {
            Google::SearchConsole => DOMAIN,
            Google::Analytics => EXAMPLE,
        };
        property.to_owned()
    }

    fn day(&self) -> Day {
        settled_day()
    }

    fn address(&self) -> Option<String> {
        let address = "https://www.example.com/shoes".to_owned();
        (self.0 == Google::SearchConsole).then_some(address)
    }
}

#[tokio::test]
async fn both_keep_the_rules_of_a_source() {
    for google in Google::ALL {
        let source = signed_in(google, LASTING, &recorded(google));
        conformance::source(&Account(google, source)).await;
    }
}

async fn properties(google: Google, client: &Arc<Recorded>) -> Vec<(String, String, String)> {
    let source = signed_in(google, LASTING, client);
    let listed = source.properties(&call(), Nothing {}).await;
    let listed = listed.expect("the properties").into_iter();
    listed
        .map(|one| (one.id, one.label, one.scope.value))
        .collect()
}

fn listed(id: &str, label: &str, scope: &str) -> (String, String, String) {
    (id.to_owned(), label.to_owned(), scope.to_owned())
}

#[tokio::test]
async fn the_sites_an_account_may_read_are_its_properties() {
    let client = recorded(Google::SearchConsole);
    let found = properties(Google::SearchConsole, &client).await;
    let shop = "https://shop.example.org/en/";
    let blog = "https://blog.example.net/";
    let expected = [
        listed(DOMAIN, DOMAIN, "example.com"),
        listed(shop, shop, shop),
        listed(blog, blog, blog),
    ];
    assert_eq!(found, expected);
    let asked = addresses(&client);
    let sites = "https://www.googleapis.com/webmasters/v3/sites";
    assert_eq!(asked, ["https://oauth2.googleapis.com/token", sites]);
}

#[tokio::test]
async fn the_properties_of_every_account_are_listed_for_each_site_they_measure() {
    let client = recorded(Google::Analytics);
    let found = properties(Google::Analytics, &client).await;
    let expected = [
        listed(EXAMPLE, "Example", "example.com"),
        listed(
            "4343/shop.example.com",
            "Shops (shop.example.com)",
            "shop.example.com",
        ),
        listed(
            "4343/shop.example.org",
            "Shops (shop.example.org)",
            "shop.example.org",
        ),
    ];
    assert_eq!(found, expected, "an app has no site");
    let asked = addresses(&client);
    let list = "https://analyticsadmin.googleapis.com/v1beta/accountSummaries?pageSize=200";
    assert_eq!(
        asked[1..3],
        [list.to_owned(), format!("{list}&pageToken=page+two")]
    );
}

#[tokio::test]
async fn a_list_that_leads_back_to_itself_ends() {
    let page = json!({ "status": 200, "json": { "nextPageToken": "again" } });
    let page = without_body(page);
    let client = answers(&[token(), page.clone(), page]);
    let source = signed_in(Google::Analytics, LASTING, &client);
    let refused = source.properties(&call(), Nothing {}).await;
    let refused = refused.expect_err("refused");
    assert_eq!(refused.kind, Failure::Permanent);
    assert_eq!(
        refused.person.as_deref(),
        Some("The property inventory exceeded the discovery limit.")
    );
    assert_eq!(client.asked().len(), 3);
}

fn rows_of(property: &str, day: Day, page_token: Option<String>) -> SearchDayAsk {
    SearchDayAsk {
        property: property.to_owned(),
        day,
        search_type: SearchType::Web,
        page_token,
    }
}

async fn day_of(source: &dyn SiteSource, ask: SearchDayAsk) -> Answer<SearchDayPage> {
    source.search_day(&call(), ask).await
}

#[tokio::test]
async fn the_rows_of_a_day_come_by_query_page_country_and_device() {
    let client = recorded(Google::SearchConsole);
    let source = signed_in(Google::SearchConsole, LASTING, &client);
    let page = day_of(&*source, rows_of(DOMAIN, settled_day(), None)).await;
    let page = page.expect("a page");
    assert_eq!((page.next, page.cut, page.settled), (None, false, true));
    assert_eq!(page.rows.len(), 3);
    let first = &page.rows[0];
    assert_eq!(
        (first.query.as_str(), first.page.as_str()),
        ("blue shoes", "https://www.example.com/shoes")
    );
    assert_eq!(
        (first.country.as_str(), first.device),
        ("USA", Device::Mobile)
    );
    assert_eq!((first.clicks, first.impressions), (12, 300));
    assert!((first.position - 4.25).abs() < 1e-9);
    assert_eq!(
        sent(&client, 1),
        json!({
            "startDate": "2026-02-20",
            "endDate": "2026-02-20",
            "type": "web",
            "dimensions": ["date", "query", "page", "country", "device"],
            "dataState": "all",
            "rowLimit": 25_000,
            "startRow": 0,
        })
    );
    let open = Day(date!(2026 - 02 - 28));
    let page = day_of(&*source, rows_of(DOMAIN, open, None)).await;
    assert!(!page.expect("a page").settled, "Google still collects it");
    let bearer = (
        "authorization".to_owned(),
        "Bearer made-up-token".to_owned(),
    );
    let asked = client.asked();
    assert_eq!(asked.len(), 3, "one token for both days");
    assert!(asked[1..].iter().all(|one| one.headers.contains(&bearer)));
}

/// A full page of rows, the first one with this number.
fn full_page(first: u64) -> Value {
    let row = |number: u64| {
        let page = format!("https://example.com/{number}");
        json!({
            "keys": ["2026-02-20", "shoes", page, "usa", "MOBILE"],
            "clicks": 0,
            "impressions": 1,
            "position": 1,
        })
    };
    let rows: Vec<Value> = (first..first + ROWS_PER_PAGE).map(row).collect();
    page(&rows)
}

#[tokio::test]
async fn a_day_with_as_many_rows_as_google_gives_is_cut() {
    let client = answers(&[token(), full_page(0), full_page(ROWS_PER_PAGE)]);
    let source = signed_in(Google::SearchConsole, LASTING, &client);
    let first = day_of(&*source, rows_of(DOMAIN, settled_day(), None)).await;
    let first = first.expect("a page");
    assert_eq!((first.rows.len(), first.cut), (25_000, false));
    assert!(first.next.is_some());
    let last = day_of(&*source, rows_of(DOMAIN, settled_day(), first.next)).await;
    let last = last.expect("a page");
    assert_eq!((last.next, last.cut), (None, true));
    assert_eq!(sent(&client, 2)["startRow"], 25_000);
}

#[tokio::test]
async fn the_totals_count_the_queries_google_hides() {
    let client = recorded(Google::SearchConsole);
    let source = signed_in(Google::SearchConsole, LASTING, &client);
    let ask = SearchTotalsAsk {
        property: DOMAIN.to_owned(),
        first: settled_day(),
        last: settled_day(),
        search_type: SearchType::Web,
        site: Some("example.com".to_owned()),
    };
    let totals = source.search_totals(&call(), ask).await;
    let totals = totals.expect("the totals");
    let counted: Vec<_> = totals
        .iter()
        .map(|one| (one.country.as_str(), one.clicks, one.impressions))
        .collect();
    assert_eq!(counted, [("USA", 20, 700), ("GBR", 1, 25)]);
    assert!(totals.iter().all(|one| one.settled));
    let body = sent(&client, 1);
    assert_eq!(body["aggregationType"], "byPage", "as the rows are counted");
    assert_eq!(body["dimensions"], json!(["date", "country", "device"]));
    assert_eq!(body.get("dimensionFilterGroups"), None, "the whole domain");
}

fn totals_of(property: &str, site: &str) -> SearchTotalsAsk {
    SearchTotalsAsk {
        property: property.to_owned(),
        first: settled_day(),
        last: settled_day(),
        search_type: SearchType::Web,
        site: Some(site.to_owned()),
    }
}

/// A project may stand below the domain of the property. Its neighbours' clicks are not its own.
#[tokio::test]
async fn a_project_below_the_domain_gets_the_totals_of_its_own_pages() {
    let client = recorded(Google::SearchConsole);
    let source = signed_in(Google::SearchConsole, LASTING, &client);
    let ask = totals_of(DOMAIN, "shop.example.com");
    let totals = source.search_totals(&call(), ask).await;
    let totals = totals.expect("the totals");
    assert_eq!((totals.len(), totals[0].clicks), (1, 2));
    let pages = json!([{ "filters": [{
        "dimension": "page",
        "operator": "includingRegex",
        "expression": r"(?i)^https?://([a-z0-9-]+\.)*shop\.example\.com(:[0-9]+)?(/|$)",
    }] }]);
    assert_eq!(sent(&client, 1)["dimensionFilterGroups"], pages);

    let client = answers(&[]);
    let source = signed_in(Google::SearchConsole, LASTING, &client);
    for (property, site) in [
        (DOMAIN, "example.org"),
        ("https://shop.example.com/", "example.com"),
        ("no property", "example.com"),
    ] {
        let refused = source
            .search_totals(&call(), totals_of(property, site))
            .await
            .expect_err("refused");
        let end = (refused.kind, refused.code.as_ref());
        assert_eq!(end, (Failure::Permanent, SITE_NOT_SUPPORTED), "{property}");
    }
    assert_eq!(client.asked().len(), 0);
}

#[tokio::test]
async fn an_empty_day_of_the_web_is_asked_again_while_google_may_still_count_it() {
    let (open, over) = (date!(2026 - 02 - 27), date!(2026 - 02 - 26));
    for (search_type, day, settled) in [
        (SearchType::Web, open, false),
        (SearchType::Web, over, true),
        (SearchType::News, open, true),
        (SearchType::Image, open, true),
        (SearchType::News, date!(2026 - 03 - 01), false),
    ] {
        let client = answers(&[token(), page(&[])]);
        let source = signed_in(Google::SearchConsole, LASTING, &client);
        let ask = SearchDayAsk {
            search_type,
            ..rows_of(DOMAIN, Day(day), None)
        };
        let page = day_of(&*source, ask).await.expect("a page");
        let end = (page.rows.len(), page.settled);
        assert_eq!(end, (0, settled), "{search_type:?} {day}");
    }
}

#[tokio::test]
async fn totals_without_an_end_are_refused() {
    let full = full_page(0);
    let client = answers(&[token(), full.clone(), full.clone(), full.clone(), full]);
    let source = signed_in(Google::SearchConsole, LASTING, &client);
    let refused = source
        .search_totals(&call(), totals_of(DOMAIN, "example.com"))
        .await
        .expect_err("refused");
    let end = (refused.kind, refused.code.as_ref());
    assert_eq!(end, (Failure::Permanent, "endless_answer"));
    assert_eq!(client.asked().len(), 5);
}

#[tokio::test]
async fn results_without_a_position_are_not_offered() {
    let client = answers(&[]);
    let source = signed_in(Google::SearchConsole, LASTING, &client);
    for search_type in [SearchType::Discover, SearchType::GoogleNews] {
        let mut ask = rows_of(DOMAIN, settled_day(), None);
        ask.search_type = search_type;
        let refused = day_of(&*source, ask).await.expect_err("refused");
        assert_eq!(refused.code, "not_offered");
    }
}

/// What a person reads of a failure, with its kind and the wait.
fn said(failed: &CallError) -> (Failure, Option<&str>, Option<u64>) {
    (failed.kind, failed.person.as_deref(), failed.wait_seconds)
}

#[tokio::test]
async fn a_refusal_says_what_it_means_and_a_failure_of_google_how_long_to_wait() {
    let ended = "Google refused the saved Search Console sign-in. Connect Search Console again, then check again.";
    let later = "Google could not be reached to renew the Search Console sign-in.";
    let closed =
        "The connected Google account cannot read sc-domain:other.example in Search Console.";
    for (refresh, property, expected) in [
        (
            "revoked-refresh",
            DOMAIN,
            (Failure::Halt, Some(ended), None),
        ),
        (
            "unlucky-refresh",
            DOMAIN,
            (Failure::Retry, Some(later), Some(60)),
        ),
        (
            LASTING,
            "sc-domain:other.example",
            (Failure::Permanent, Some(closed), None),
        ),
        (
            LASTING,
            "sc-domain:busy.example",
            (Failure::Retry, None, Some(900)),
        ),
        (
            LASTING,
            "sc-domain:down.example",
            (Failure::Retry, None, Some(60)),
        ),
    ] {
        let client = recorded(Google::SearchConsole);
        let source = signed_in(Google::SearchConsole, refresh, &client);
        let failed = day_of(&*source, rows_of(property, settled_day(), None)).await;
        let failed = failed.expect_err("no rows");
        assert_eq!(said(&failed), expected, "{refresh} {property}");
        let whole = format!("{failed:?}");
        for secret in [
            "refresh\"",
            "made-up-token",
            "made-up-secret",
            "words of Google",
        ] {
            assert!(!whole.contains(secret), "{secret} in {whole}");
        }
    }
}

#[tokio::test]
async fn a_sign_in_is_checked_by_what_it_reads() {
    for (google, count) in [(Google::SearchConsole, 3), (Google::Analytics, 4)] {
        let check = async |refresh: &str| {
            let account = [
                ("clientId", "made-up-client"),
                ("clientSecret", "made-up-secret"),
                ("refreshToken", refresh),
            ];
            let host = handle(&google, &account, recorded(google) as _, TEST_NOW);
            google.verify(host).await.expect("an answer")
        };
        let title = google.manifest().title;
        let note = Some(format!("The sign-in reads {count} properties at {title}."));
        assert_eq!(check(LASTING).await, Verified::Works { note });
        let refused = check("revoked-refresh").await;
        assert!(matches!(refused, Verified::Refused { .. }), "{refused:?}");
    }
}

async fn inspected(
    client: &Arc<Recorded>,
    property: &str,
    address: &str,
) -> Result<Inspection, InspectionRefused> {
    let source = signed_in(Google::SearchConsole, LASTING, client);
    let ask = InspectAsk {
        property: property.to_owned(),
        address: address.to_owned(),
    };
    source.inspect(&call(), ask).await.expect("an answer")
}

#[tokio::test]
async fn an_indexed_address_comes_back_with_its_coverage_last_crawl_and_report_link() {
    let client = recorded(Google::SearchConsole);
    let found = inspected(&client, DOMAIN, "https://www.example.com/shoes").await;
    let expected = Inspection {
        indexed: true,
        verdict: "PASS".to_owned(),
        coverage: Some("Submitted and indexed".to_owned()),
        last_crawl_at: Some(datetime!(2026-02-27 08:15 UTC)),
        report_link: Some(
            "https://search.google.com/search-console/inspect?resource_id=x".to_owned(),
        ),
    };
    assert_eq!(found, Ok(expected));
    let body = sent(&client, 1);
    let asked = json!({ "inspectionUrl": "https://www.example.com/shoes", "siteUrl": DOMAIN });
    assert_eq!(body, asked);
}

#[tokio::test]
async fn an_address_not_indexed_yet_says_so_and_a_report_link_elsewhere_is_dropped() {
    let client = recorded(Google::SearchConsole);
    let state = |verdict: &str, coverage: Option<&str>| Inspection {
        indexed: false,
        verdict: verdict.to_owned(),
        coverage: coverage.map(str::to_owned),
        last_crawl_at: None,
        report_link: None,
    };
    let found = inspected(&client, DOMAIN, "https://www.example.com/new").await;
    let waiting = "Discovered - currently not indexed";
    assert_eq!(found, Ok(state("NEUTRAL", Some(waiting))));
    let found = inspected(&client, DOMAIN, "https://www.example.com/unknown").await;
    assert_eq!(found, Ok(state("VERDICT_UNSPECIFIED", None)));
}

#[tokio::test]
async fn an_address_outside_the_property_is_refused_before_any_call() {
    let blog = "https://www.example.com/blog/";
    for (property, address) in [
        (DOMAIN, "https://example.com.elsewhere.example/a"),
        (DOMAIN, "/shoes"),
        (blog, "https://www.example.com/shop/a"),
        (blog, "http://www.example.com/blog/a"),
        ("example.com", "https://example.com/"),
    ] {
        let client = answers(&[]);
        let refused = inspected(&client, property, address).await;
        let sentence =
            format!("The connected Search Console property {property} does not cover {address}.");
        let retry = false;
        assert_eq!(refused, Err(InspectionRefused { sentence, retry }));
    }
}

#[tokio::test]
async fn each_refusal_of_an_inspection_says_whether_asking_again_later_can_help() {
    let status = |status: u16| json!({ "status": status, "json": {} });
    let lost = |reason: &str| json!({ "reason": reason });
    for (answer, sentence, retry) in [
        (
            status(403),
            "The connected Google account cannot read sc-domain:example.com in Search Console.",
            false,
        ),
        (
            status(400),
            "Search Console did not accept this address for sc-domain:example.com.",
            false,
        ),
        (
            status(429),
            "Search Console reached its inspection limit for sc-domain:example.com for now.",
            true,
        ),
        (status(500), "Search Console answered 500.", true),
        (status(404), "Search Console answered 404.", true),
        (
            lost("timed_out"),
            "Search Console did not answer within 30 seconds.",
            true,
        ),
        (
            lost("connection_refused"),
            "Search Console could not be reached.",
            true,
        ),
        (
            json!({ "status": 200, "text": "no object" }),
            "Search Console sent an answer Pinler could not read.",
            true,
        ),
    ] {
        let client = answers(&[token(), answer]);
        let refused = inspected(&client, DOMAIN, "https://example.com/a").await;
        let sentence = sentence.to_owned();
        assert_eq!(refused, Err(InspectionRefused { sentence, retry }));
    }
    let client = answers(&[status(503)]);
    let refused = inspected(&client, DOMAIN, "https://example.com/a").await;
    let sentence = "Google could not be reached to renew the Search Console sign-in.".to_owned();
    let retry = true;
    assert_eq!(refused, Err(InspectionRefused { sentence, retry }));
}

#[tokio::test]
async fn a_sign_in_that_ended_stops_the_account_and_no_page() {
    for given in [
        vec![json!({ "status": 400, "json": { "error": "invalid_grant" } })],
        vec![token(), json!({ "status": 401, "json": {} })],
    ] {
        let source = signed_in(Google::SearchConsole, LASTING, &answers(&given));
        let ask = InspectAsk {
            property: DOMAIN.to_owned(),
            address: "https://example.com/a".to_owned(),
        };
        let refused = source.inspect(&call(), ask).await.expect_err("refused");
        let end = (refused.kind, refused.code.as_ref());
        assert_eq!(end, (Failure::Halt, ACCOUNT_REFUSED));
    }
}

#[tokio::test]
async fn an_account_without_a_sign_in_is_refused_before_any_call() {
    let client = answers(&[]);
    let google = Google::SearchConsole;
    let host = handle(&google, &[], Arc::clone(&client) as _, TEST_NOW);
    let source = source_of(&google, host);
    let configured = source.configured(&call(), Nothing {}).await;
    assert_eq!(configured, Ok(false));
    let ask = InspectAsk {
        property: DOMAIN.to_owned(),
        address: "https://example.com/a".to_owned(),
    };
    let refused = source.inspect(&call(), ask).await.expect_err("refused");
    let sentence = "Connect Search Console with a property, then check again.";
    assert_eq!(said(&refused), (Failure::Halt, Some(sentence), None));
    assert_eq!(client.asked().len(), 0);
}

fn visits_of(property: &str, page_token: Option<String>) -> VisitDayAsk {
    VisitDayAsk {
        property: property.to_owned(),
        day: settled_day(),
        page_token,
        site: None,
    }
}

async fn visits(source: &dyn SiteSource, ask: VisitDayAsk) -> Answer<VisitDayPage> {
    source.visit_day(&call(), ask).await
}

#[tokio::test]
async fn the_visits_of_a_day_come_by_landing_page_channel_and_source() {
    let client = recorded(Google::Analytics);
    let source = signed_in(Google::Analytics, LASTING, &client);
    let page = visits(&*source, visits_of(EXAMPLE, None)).await;
    let page = page.expect("a page");
    assert_eq!((page.next, page.cut, page.settled), (None, false, true));
    let seen: Vec<_> = page
        .rows
        .iter()
        .map(|row| (row.page.as_str(), row.source.as_deref(), row.sessions))
        .collect();
    assert_eq!(
        seen,
        [
            ("/", None, Some(30)),
            ("/shoes", Some("google"), Some(12)),
            ("/shoes", Some("assistant.example.org"), Some(3)),
        ],
        "a visit without a page is left out"
    );
    let earned = page.rows[1].revenue.as_ref().expect("an amount");
    assert_eq!(
        (earned.micros, earned.currency.as_str()),
        (59_900_000, "EUR")
    );
    let body = sent(&client, 1);
    let hosts = json!({
        "filter": {
            "fieldName": "hostName",
            "stringFilter": {
                "matchType": "FULL_REGEXP",
                "value": r"([a-z0-9-]+\.)*example\.com",
                "caseSensitive": false,
            },
        },
    });
    assert_eq!(body["dimensionFilter"], hosts);
    let again = visits(&*source, visits_of(EXAMPLE, None)).await;
    again.expect("the same page");
    assert_eq!(client.asked().len(), 3, "the token is asked for once");
}

#[tokio::test]
async fn a_project_gets_the_visits_of_its_own_hosts() {
    let client = recorded(Google::Analytics);
    let source = signed_in(Google::Analytics, LASTING, &client);
    let ask = |site: &str| VisitDayAsk {
        site: Some(site.to_owned()),
        ..visits_of(EXAMPLE, None)
    };
    for (site, hosts) in [
        ("example.com", r"([a-z0-9-]+\.)*example\.com"),
        ("www.example.com", r"([a-z0-9-]+\.)*example\.com"),
        ("Shop.example.com", r"([a-z0-9-]+\.)*shop\.example\.com"),
    ] {
        let page = visits(&*source, ask(site)).await;
        page.expect("a page");
        let body = sent(&client, client.asked().len() - 1);
        let filter = &body["dimensionFilter"]["filter"]["stringFilter"]["value"];
        assert_eq!(filter, hosts, "{site}");
    }
    let count = client.asked().len();
    let refused = visits(&*source, ask("example.org")).await;
    let refused = refused.expect_err("refused");
    assert_eq!(refused.code, SITE_NOT_SUPPORTED);
    assert_eq!(client.asked().len(), count);
}

#[tokio::test]
async fn a_second_site_of_a_property_has_its_own_visits() {
    let client = recorded(Google::Analytics);
    let source = signed_in(Google::Analytics, LASTING, &client);
    let page = visits(&*source, visits_of("4343/shop.example.org", None)).await;
    let page = page.expect("a page");
    assert!(page.cut, "Google put some of them into one row");
    assert_eq!(page.rows.len(), 1);
    assert_eq!(client.asked().len(), 2, "the property names its site");
    for (property, asked) in [("4343", 0), ("4747/example.com", 2), ("seven", 0)] {
        let client = recorded(Google::Analytics);
        let source = signed_in(Google::Analytics, LASTING, &client);
        let refused = visits(&*source, visits_of(property, None)).await;
        let refused = refused.expect_err("refused");
        let end = (refused.kind, refused.code.as_ref());
        assert_eq!(end, (Failure::Permanent, "unknown_property"), "{property}");
        assert_eq!(client.asked().len(), asked, "{property}");
    }
}

#[tokio::test]
async fn a_long_day_of_visits_comes_in_pages() {
    let row = |number: u64| {
        json!({
            "dimensionValues": [
                { "value": format!("/{number}") }, { "value": "Direct" }, { "value": "(direct)" },
            ],
            "metricValues": [{ "value": "1" }, { "value": "1" }, { "value": "0" }, { "value": "0" }],
        })
    };
    let given = |numbers: std::ops::Range<u64>| {
        let rows: Vec<Value> = numbers.map(row).collect();
        json!({ "status": 200, "json": { "rows": rows, "rowCount": VISITS_PER_PAGE + 1 } })
    };
    let whole = VISITS_PER_PAGE;
    let client = answers(&[token(), given(0..whole), given(whole..whole + 1)]);
    let source = signed_in(Google::Analytics, LASTING, &client);
    let property = "4242/example.com";
    let first = visits(&*source, visits_of(property, None)).await;
    let first = first.expect("a page");
    assert_eq!(first.rows.len(), 10_000);
    let last = visits(&*source, visits_of(property, first.next)).await;
    let last = last.expect("a page");
    assert_eq!((last.rows.len(), last.next), (1, None));
    assert_eq!(sent(&client, 2)["offset"], "10000");
}

#[tokio::test]
async fn a_day_google_may_not_have_counted_in_full_says_so() {
    let sampled = json!([{ "samplesReadCount": "1", "samplingSpaceSize": "2" }]);
    for (metadata, is_cut) in [
        (json!({ "currencyCode": "EUR" }), false),
        (json!({ "subjectToThresholding": true }), true),
        (json!({ "dataLossFromOtherRow": true }), true),
        (json!({ "samplingMetadatas": sampled }), true),
    ] {
        let answer = json!({ "status": 200, "json": { "rowCount": 0, "metadata": metadata } });
        let client = answers(&[token(), answer]);
        let source = signed_in(Google::Analytics, LASTING, &client);
        let read = visits(&*source, visits_of("4242/example.com", None)).await;
        assert_eq!(read.expect("a day").cut, is_cut, "{metadata}");
    }
}
