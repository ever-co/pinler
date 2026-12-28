// SPDX-License-Identifier: Apache-2.0
//! The life of a prospect, as the old app's own tests told it: found, imported, read, shortlisted, skipped, blocked and
//! left out by the targeting.

use axum::http::{Method, StatusCode};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use ever_pinler_visibility_api::testing::FakeVisibility;
use ever_pinler_visibility_api::{CitingPage, Figure, Figures};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::send;
use super::world::World;
use crate::tables::kinds::ProspectState;
use crate::{prospects, settings};

const ROUNDUP: &str = r#"<html lang="en"><head><title>Best salon apps &amp; tools</title></head><body><h1>Salon apps</h1><p>We like <a href="https://rival.example/pricing">Rival</a> for small salons.</p></body></html>"#;
const FRENCH: &str = r#"<html lang="fr-FR"><head><title>Les 10 meilleures applis</title></head><body><p>Rival</p></body></html>"#;
const LINKED: &str = r#"<html lang="en"><body><p>Try <a href="https://slotwise.example.com/">Slotwise</a>.</p></body></html>"#;

const ON_THE_ROUNDUP: &str = "https://blog.example.org/salon-roundup";
const RANKED: &str = "https://lists.example.net/top-10-booking";

/// Pages answers cite, sites that link to a competitor and ranked lists, with the project's own site, a saved competitor
/// and a site that gets blocked among them. The two runs are the one of links and the one of a search.
async fn evidence() -> (World, String, String) {
    let mut world = World::new().await;
    for (path, source) in [
        ("/salon-roundup", ROUNDUP),
        ("/salon-roundup-2", ROUNDUP),
        ("/top-10-booking", FRENCH),
        ("/already", LINKED),
    ] {
        world.sites.serve(path, source);
    }
    world.competitors(0, &["rival.example"]).await;
    world.cite(ON_THE_ROUNDUP, 2);
    world.cite("https://news.example.net/salons", 1);
    let rival = json!({ "competitor": "rival.example" });
    let links = world.run(
        "link-gap",
        json!({ "targets": { "1": "rival.example" } }),
        json!([
            { "kind": "link-gap", "label": "directory.example.com", "value": 12, "details": rival },
            { "kind": "link-gap", "label": "www.rival.example", "value": 3, "details": rival },
            { "kind": "link-gap", "label": "blocked.example", "value": 1, "details": rival },
        ]),
        0,
    );
    let search = world.run(
        "rank",
        json!({ "keyword": "salon booking app" }),
        json!([
            { "kind": "supplier", "label": "Source", "value": "Archived" },
            { "kind": "organic-result", "label": "The 10 best salon booking apps", "value": 3, "url": "https://lists.example.net/top-10-booking/" },
            { "kind": "organic-result", "label": "How to cut no-shows", "value": 4, "url": "https://howto.example.com/no-shows" },
            { "kind": "organic-result", "label": "Best booking apps", "value": 1, "url": "https://slotwise.example.com/best" },
        ]),
        0,
    );
    (world, links, search)
}

async fn refresh(world: &World) -> Value {
    world.post("prospects/refresh", json!({})).await
}

fn done(added: u64, updated: u64, left_out: u64) -> Value {
    json!({ "added": added, "updated": updated, "leftOut": left_out })
}

fn addresses(list: &Value) -> Vec<&str> {
    let prospects = list["prospects"].as_array().expect("a list").iter();
    let mut addresses: Vec<&str> = prospects
        .filter_map(|one| one["address"].as_str())
        .collect();
    addresses.sort_unstable();
    addresses
}

/// The kinds or details of the reasons of a prospect.
fn said<'a>(prospect: &'a Value, member: &str) -> Vec<&'a str> {
    let reasons = prospect["reasons"].as_array().expect("reasons").iter();
    reasons.filter_map(|one| one[member].as_str()).collect()
}

#[tokio::test]
async fn prospects_come_from_cited_pages_links_and_ranked_lists() {
    let (world, links, search) = evidence().await;
    let block = json!({ "domains": ["https://Blocked.example/x"] });
    let blocked = world.post("outreach/blocked-domains", block).await;
    let expected = json!({ "domains": ["blocked.example"], "skipped": 0 });
    assert_eq!(blocked, expected);

    assert_eq!(refresh(&world).await, done(4, 0, 0));
    let list = world.get("prospects").await;
    assert_eq!(
        (&list["total"], &list["limit"], &list["offset"]),
        (&json!(4), &json!(50), &json!(0))
    );
    assert_eq!(
        list["counts"],
        json!({ "open": 4, "shortlisted": 0, "skipped": 0 })
    );
    let found = [
        ON_THE_ROUNDUP,
        "https://directory.example.com/",
        RANKED,
        "https://news.example.net/salons",
    ];
    assert_eq!(addresses(&list), found);

    let cited = world.prospect(ON_THE_ROUNDUP).await;
    assert_eq!(
        said(&cited, "detail"),
        ["Answers cite it for 2 buyer questions"]
    );
    assert!(
        cited["reasons"][0]["runId"].is_string() && cited["reasons"][0]["observation"].is_number()
    );
    assert!(cited["reasons"][0].get("subject").is_none());
    let site = world.prospect("https://directory.example.com/").await;
    assert_eq!(site["site"], json!(true));
    let expected = json!([{
        "kind": "link-gap", "detail": "Links to rival.example (12 links), not to you",
        "runId": links, "observation": 0, "subject": "rival.example"
    }]);
    assert_eq!(site["reasons"], expected);
    let ranked = world.prospect(RANKED).await;
    assert_eq!(ranked["title"], "The 10 best salon booking apps");
    let expected = json!([{
        "kind": "ranking-list", "detail": "Ranks 3 for \"salon booking app\"",
        "runId": search, "observation": 1, "subject": "salon booking app"
    }]);
    assert_eq!(ranked["reasons"], expected);

    assert_eq!(refresh(&world).await, done(0, 0, 0));
    let id = site["id"].as_str().expect("its id");
    assert_eq!(world.get(&format!("prospects/{id}")).await, site);
}

#[tokio::test]
async fn the_list_shows_one_kind_one_site_or_one_state() {
    let (world, ..) = evidence().await;
    refresh(&world).await;
    let gaps = world.get("prospects?reason=link-gap").await;
    assert_eq!(
        addresses(&gaps),
        ["https://blocked.example/", "https://directory.example.com/"]
    );
    let on_site = world.get("prospects?host=www.blog.example.org").await;
    assert_eq!(addresses(&on_site), [ON_THE_ROUNDUP]);
    let skipped = world.get("prospects?state=skipped").await;
    assert_eq!(
        (&skipped["total"], &skipped["counts"]["open"]),
        (&json!(0), &json!(5))
    );
    let page = world.get("prospects?limit=2&offset=4").await;
    assert_eq!((addresses(&page).len(), &page["total"]), (1, &json!(5)));
    for (query, sentence) in [
        ("state=done", "Give state as open, shortlisted or skipped."),
        ("state=", "Give state as open, shortlisted or skipped."),
        (
            "reason=guess",
            "Give reason as cited, leaves-you-out, link-gap, ranking-list, imported.",
        ),
        (
            "host=two%20words",
            "Give host as a site, such as example.com.",
        ),
        ("host=", "Give host as a site, such as example.com."),
    ] {
        let path = format!("prospects?{query}");
        let refused = world.refused(Method::GET, &path, None).await;
        assert_eq!(refused, (400, sentence.to_owned()), "{query}");
    }
}

#[tokio::test]
async fn another_workspace_finds_no_prospect() {
    let (world, ..) = evidence().await;
    refresh(&world).await;
    let site = world.prospect("https://directory.example.com/").await;
    let id = site["id"].as_str().expect("its id");
    let [_, birch] = two_workspaces();
    let project = World::project().uuid();
    for path in ["prospects".to_owned(), format!("prospects/{id}")] {
        let path = format!("/v1/projects/{project}/{path}");
        let answer = send(
            &world.host(),
            &operator_of(&birch),
            Method::GET,
            &path,
            None,
        )
        .await;
        assert_eq!(answer.0, StatusCode::NOT_FOUND);
    }
    let unknown = format!("prospects/{}", Uuid::nil());
    let nobody = (404, "This prospect is not in this project.".to_owned());
    assert_eq!(world.refused(Method::GET, &unknown, None).await, nobody);
    let change = Some(json!({ "state": "open" }));
    assert_eq!(world.refused(Method::PATCH, &unknown, change).await, nobody);
    let read = format!("{unknown}/check");
    assert_eq!(world.refused(Method::POST, &read, None).await, nobody);
}

#[tokio::test]
async fn a_prospect_is_shortlisted_from_a_fresh_reading_once_per_site() {
    let (mut world, ..) = evidence().await;
    refresh(&world).await;
    let shortlist = || json!({ "state": "shortlisted" });
    let cited = world.prospect(ON_THE_ROUNDUP).await;
    let unread = world.refuses(&cited, shortlist()).await;
    assert_eq!(
        unread,
        "Read the page first, so Pinler knows it is live and does not link you yet."
    );

    let checked = world.check(&cited).await;
    let mut reading = checked["reading"].clone();
    let at = reading["checkedAt"].take();
    assert!(at.is_string());
    let expected = json!({
        "state": "found", "linksProduct": false, "mentionsProduct": false,
        "competitorsLinked": ["rival.example"], "competitorsMentioned": [], "language": "en",
        "checkedAt": null
    });
    assert_eq!(reading, expected);
    assert_eq!(checked["title"], "Best salon apps & tools");
    assert_eq!(said(&checked, "kind"), ["cited", "leaves-you-out"]);
    assert_eq!(
        said(&checked, "detail")[1],
        "Names rival.example, not your product"
    );
    let (status, shortlisted) = world.change(&cited, shortlist()).await;
    assert_eq!(
        (status, &shortlisted["state"]),
        (StatusCode::OK, &json!("shortlisted"))
    );

    let lines = json!({
        "addresses": ["blog.example.org/salon-roundup-2", "https://example.com/already"],
        "note": "From a newsletter"
    });
    let imported = world.post("prospects/import", lines).await;
    assert_eq!(imported, json!({ "added": 2, "updated": 0, "refused": [] }));
    let second = world
        .prospect("https://blog.example.org/salon-roundup-2")
        .await;
    let expected = json!([{
        "kind": "imported", "detail": "From a newsletter", "runId": null, "observation": null
    }]);
    assert_eq!(second["reasons"], expected);
    let plain = json!({ "addresses": ["plain.example.net"] });
    assert_eq!(world.post("prospects/import", plain).await["added"], 1);
    let plain = world.prospect("https://plain.example.net/").await;
    assert_eq!(said(&plain, "detail"), ["Added by hand"]);
    world.check(&second).await;
    assert_eq!(
        world.refuses(&second, shortlist()).await,
        "Another address of blog.example.org is already shortlisted: https://blog.example.org/salon-roundup. Keep one per site, so the site gets one pitch."
    );

    let linked = world.prospect("https://example.com/already").await;
    world.check(&linked).await;
    let sentence = world.refuses(&linked, shortlist()).await;
    assert_eq!(
        sentence,
        "The page already links to your product. Skip it instead."
    );
    world.now += Duration::days(31);
    let old = world.refuses(&second, shortlist()).await;
    assert_eq!(
        old,
        "Read the page again: the last reading is more than 30 days old."
    );
}

#[tokio::test]
async fn a_page_that_is_gone_is_skipped_with_a_reason() {
    let (world, ..) = evidence().await;
    refresh(&world).await;
    let news = world.prospect("https://news.example.net/salons").await;
    let gone = world.check(&news).await;
    assert_eq!(gone["reading"]["state"], "gone");
    let sentence = world
        .refuses(&news, json!({ "state": "shortlisted" }))
        .await;
    assert_eq!(
        sentence,
        "The page is gone, so there is nothing to ask about. Skip it instead."
    );
    let (status, silent) = world.change(&news, json!({ "state": "skipped" })).await;
    let sentence = "Say in a few words why you skip it, such as \"Not about salons\".";
    assert_eq!(
        (status, &silent["message"]),
        (StatusCode::BAD_REQUEST, &json!(sentence))
    );
    let skip = json!({ "state": "skipped", "skipReason": " Page removed " });
    let (_, skipped) = world.change(&news, skip).await;
    assert_eq!(
        (&skipped["state"], &skipped["skipReason"]),
        (&json!("skipped"), &json!("Page removed"))
    );
    let (_, open) = world.change(&news, json!({ "state": "open" })).await;
    assert_eq!(
        (&open["state"], &open["skipReason"]),
        (&json!("open"), &Value::Null)
    );
}

#[tokio::test]
async fn targeting_keeps_languages_and_leaves_reasons_out() {
    let (world, ..) = evidence().await;
    refresh(&world).await;
    let nothing = json!({
        "revision": 0, "skipReasons": [], "languages": [], "blockedDomains": [], "updatedAt": null
    });
    assert_eq!(world.get("outreach/targeting").await, nothing);
    let targeting = |revision: i32, skipped: Value, languages: Value| json!({ "revision": revision, "skipReasons": skipped, "languages": languages });
    let english = targeting(0, json!([]), json!([" EN", "en"]));
    let saved = world.put("outreach/targeting", english).await;
    assert_eq!(
        (&saved["revision"], &saved["languages"]),
        (&json!(1), &json!(["en"]))
    );
    assert!(saved["updatedAt"].is_string());
    let put = async |body: Value| {
        world
            .refused(Method::PUT, "outreach/targeting", Some(body))
            .await
    };
    let changed = "The targeting changed since you opened it. Open it again, then save.";
    assert_eq!(
        put(targeting(0, json!([]), json!([]))).await,
        (409, changed.to_owned())
    );
    let wrong = "Give each language as its two or three letter code, such as en or fr.";
    assert_eq!(
        put(targeting(1, json!([]), json!(["e1"]))).await,
        (400, wrong.to_owned())
    );

    let ranked = world.prospect(RANKED).await;
    assert_eq!(world.check(&ranked).await["reading"]["language"], "fr");
    let sentence = world
        .refuses(&ranked, json!({ "state": "shortlisted" }))
        .await;
    assert_eq!(
        sentence,
        "The page is in fr, a language your targeting leaves out."
    );

    let narrow = targeting(1, json!(["ranking-list"]), json!(["en"]));
    let narrowed = world.put("outreach/targeting", narrow.clone()).await;
    assert_eq!(narrowed["revision"], 2);
    let mut again = narrow;
    again["revision"] = json!(2);
    assert_eq!(
        world.put("outreach/targeting", again).await,
        narrowed,
        "nothing changed"
    );
    assert_eq!(refresh(&world).await, done(0, 0, 1));
    let id = ranked["id"].as_str().expect("its id");
    let left = world.get(&format!("prospects/{id}")).await;
    assert_eq!(
        (&left["state"], &left["skipReason"]),
        (&json!("skipped"), &json!("Left out by your targeting."))
    );
}

#[tokio::test]
async fn blocking_a_site_skips_its_prospects_with_those_below_it() {
    let (world, ..) = evidence().await;
    refresh(&world).await;
    let lines = json!({ "addresses": [
        "example", "slotwise.example.com/pricing", "rival.example", "directory.example.com",
        "https://blog.example.org/salon-roundup/?utm_source=list", "fresh.example.org"
    ] });
    let imported = world.post("prospects/import", lines).await;
    let expected = json!({ "added": 1, "updated": 2, "refused": [
        { "line": "example", "reason": "Not a web address." },
        { "line": "slotwise.example.com/pricing", "reason": "Your own site." },
        { "line": "rival.example", "reason": "A saved competitor's site." }
    ] });
    assert_eq!(imported, expected);

    let cited = world.prospect(ON_THE_ROUNDUP).await;
    world.check(&cited).await;
    world
        .change(&cited, json!({ "state": "shortlisted" }))
        .await;
    let org = json!({ "domains": ["example.org"] });
    let blocked = world.post("outreach/blocked-domains", org.clone()).await;
    assert_eq!(blocked, json!({ "domains": ["example.org"], "skipped": 2 }));
    for address in [ON_THE_ROUNDUP, "https://fresh.example.org/"] {
        let skipped = world.prospect(address).await;
        assert_eq!(
            (&skipped["state"], &skipped["skipReason"]),
            (&json!("skipped"), &json!("Blocked: example.org."))
        );
    }
    let lines = json!({ "addresses": ["news.example.org/a"] });
    let refused = &world.post("prospects/import", lines).await["refused"];
    let expected = json!([{ "line": "news.example.org/a", "reason": "You blocked example.org." }]);
    assert_eq!(refused, &expected);
    let twice = world.post("outreach/blocked-domains", org).await;
    assert_eq!(twice, json!({ "domains": ["example.org"], "skipped": 0 }));

    let www = json!({ "domains": ["www.example.org"] });
    let unblock = "outreach/blocked-domains/unblock";
    assert_eq!(world.post(unblock, www).await, json!({ "domains": [] }));
    let wrong = "Give each domain as its site, such as example.com.";
    for path in ["outreach/blocked-domains", unblock] {
        let none = Some(json!({ "domains": ["not a site"] }));
        assert_eq!(
            world.refused(Method::POST, path, none).await,
            (400, wrong.to_owned())
        );
    }
    assert_eq!(
        world.get("outreach/blocked-domains").await,
        json!({ "domains": [] })
    );
    assert_eq!(
        world.prospect(ON_THE_ROUNDUP).await["state"],
        "skipped",
        "nothing is reopened"
    );
}

#[tokio::test]
async fn a_project_blocks_at_most_500_sites() {
    let world = World::new().await;
    let sites: Vec<String> = (0..500)
        .map(|count| format!("site{count}.example"))
        .collect();
    let blocked = world
        .post("outreach/blocked-domains", json!({ "domains": sites }))
        .await;
    assert_eq!(blocked["domains"].as_array().map(Vec::len), Some(500));
    let one_more = Some(json!({ "domains": ["another.example"] }));
    let refused = world
        .refused(Method::POST, "outreach/blocked-domains", one_more)
        .await;
    assert_eq!(
        refused,
        (
            400,
            "Block at most 500 domains. Unblock some first.".to_owned()
        )
    );
}

#[tokio::test]
async fn many_recent_searches_do_not_hide_an_older_run_of_links() {
    let mut world = World::new().await;
    let rival = json!({ "competitor": "rival.example" });
    let link = json!([{ "kind": "link-gap", "label": "directory.example.com", "value": 4, "details": rival }]);
    world.run("link-gap", json!({}), link, 10);
    for count in 0..200 {
        let page = format!("https://howto.example.com/{count}");
        let result = json!([{ "kind": "organic-result", "label": "How to cut no-shows", "value": 1, "url": page }]);
        world.run(
            "rank",
            json!({ "keyword": format!("salon app {count}") }),
            result,
            0,
        );
    }
    assert_eq!(refresh(&world).await, done(1, 0, 0));
    let gaps = world.get("prospects?reason=link-gap").await;
    assert_eq!(addresses(&gaps), ["https://directory.example.com/"]);
}

#[tokio::test]
async fn a_page_keeps_one_ranking_per_keyword_and_a_site_one_link_per_competitor() {
    let mut world = World::new().await;
    let ranked = |world: &mut World, keyword: &str, place: u32, days: i64| {
        let result = json!([{ "kind": "organic-result", "label": "Best salon apps", "value": place, "url": "https://lists.example.net/salon-apps" }]);
        world.run("rank", json!({ "keyword": keyword }), result, days)
    };
    let gap = |world: &mut World, competitor: &str, links: u32, days: i64| {
        let details = json!({ "competitor": competitor });
        let link = json!([{ "kind": "link-gap", "label": "directory.example.com", "value": links, "details": details }]);
        world.run("link-gap", json!({}), link, days)
    };
    ranked(&mut world, "salon app", 4, 3);
    ranked(&mut world, "salon app", 3, 2);
    let newest = ranked(&mut world, "salon app", 2, 1);
    let other = ranked(&mut world, "booking app", 6, 2);
    gap(&mut world, "rival.example", 10, 3);
    let newest_gap = gap(&mut world, "rival.example", 12, 1);
    let other_gap = gap(&mut world, "bookfast.example", 2, 2);
    let told = |prospect: &Value| {
        let details = said(prospect, "detail")
            .into_iter()
            .zip(said(prospect, "runId"));
        let details = details.map(|(detail, run)| (detail.to_owned(), run.to_owned()));
        details.collect::<Vec<_>>()
    };
    let both = |one: (&str, &str), two: (&str, &str)| {
        [one, two].map(|(detail, run)| (detail.to_owned(), run.to_owned()))
    };

    assert_eq!(refresh(&world).await, done(2, 0, 0));
    let page = world.prospect("https://lists.example.net/salon-apps").await;
    let expected = both(
        ("Ranks 2 for \"salon app\"", &newest),
        ("Ranks 6 for \"booking app\"", &other),
    );
    assert_eq!(told(&page), expected);
    let site = world.prospect("https://directory.example.com/").await;
    let expected = both(
        ("Links to rival.example (12 links), not to you", &newest_gap),
        (
            "Links to bookfast.example (2 links), not to you",
            &other_gap,
        ),
    );
    assert_eq!(told(&site), expected);

    let latest = ranked(&mut world, "salon app", 1, 0);
    assert_eq!(refresh(&world).await, done(0, 1, 0));
    let moved = world.prospect("https://lists.example.net/salon-apps").await;
    let expected = both(
        ("Ranks 1 for \"salon app\"", &latest),
        ("Ranks 6 for \"booking app\"", &other),
    );
    assert_eq!(told(&moved), expected);
}

#[tokio::test]
async fn leaving_out_cited_pages_also_skips_one_that_leaves_you_out() {
    let (world, ..) = evidence().await;
    refresh(&world).await;
    let cited = world.prospect(ON_THE_ROUNDUP).await;
    assert_eq!(
        said(&world.check(&cited).await, "kind"),
        ["cited", "leaves-you-out"]
    );
    let targeting = json!({ "revision": 0, "skipReasons": ["cited"], "languages": [] });
    world.put("outreach/targeting", targeting).await;
    assert_eq!(refresh(&world).await, done(0, 0, 2));
    let left = world.prospect(ON_THE_ROUNDUP).await;
    assert_eq!(
        (&left["state"], &left["skipReason"]),
        (&json!("skipped"), &json!("Left out by your targeting."))
    );
}

#[tokio::test]
async fn a_targeting_saved_before_may_name_a_reason_that_is_no_choice_any_more() {
    let world = World::new().await;
    let refused = json!({ "revision": 0, "skipReasons": ["leaves-you-out"], "languages": [] });
    let refused = world
        .refused(Method::PUT, "outreach/targeting", Some(refused))
        .await;
    let sentence = "each value in skipReasons must be one of the following values: cited, link-gap, ranking-list, imported";
    assert_eq!(refused, (400, sentence.to_owned()));
    let txn = world.txn().await;
    let held = settings::hold(&txn, World::project(), world.now).await;
    let before = ["leaves-you-out", "ranking-list"]
        .map(str::to_owned)
        .to_vec();
    let saved = settings::save_targeting(
        &txn,
        held.expect("the settings"),
        0,
        before,
        Vec::new(),
        world.now,
    );
    saved.await.expect("a save").expect("the revision");
    txn.commit().await.expect("kept");
    let read = world.get("outreach/targeting").await;
    assert_eq!(read["skipReasons"], json!(["ranking-list"]));
    let again = json!({ "revision": read["revision"], "skipReasons": read["skipReasons"], "languages": ["en"] });
    let saved = world.put("outreach/targeting", again).await;
    assert_eq!(
        (&saved["revision"], &saved["skipReasons"]),
        (&json!(2), &json!(["ranking-list"]))
    );
}

#[tokio::test]
async fn a_newer_reading_of_the_cited_page_keeps_the_language() {
    let mut world = World::new().await;
    let address = "https://guides.example.org/top-10-booking";
    world.sites.serve("/top-10-booking", FRENCH);
    world.competitors(0, &["rival.example"]).await;
    world.cite(address, 1);
    let targeting = json!({ "revision": 0, "skipReasons": [], "languages": ["en"] });
    world.put("outreach/targeting", targeting).await;
    let page = world.get("cited-pages?owner=other").await["pages"][0]["pageId"].clone();
    let page = page.as_str().expect("its id").to_owned();
    let read_cited_page = async |world: &World| {
        world
            .post(&format!("cited-pages/{page}/check"), json!({}))
            .await;
        refresh(world).await
    };
    let shortlist = json!({ "state": "shortlisted" });

    assert_eq!(read_cited_page(&world).await, done(1, 0, 0));
    assert_eq!(
        refresh(&world).await,
        done(0, 0, 0),
        "a reading is compared as it is kept"
    );
    let unknown = world.prospect(address).await;
    assert_eq!(unknown["reading"]["language"], Value::Null);
    let sentence = world.refuses(&unknown, shortlist.clone()).await;
    assert!(
        sentence.starts_with("Pinler does not know this page's language."),
        "{sentence}"
    );
    world.now += Duration::minutes(1);
    let own = world.check(&unknown).await;
    assert_eq!(own["reading"]["language"], "fr");
    world.now += Duration::minutes(1);
    assert_eq!(read_cited_page(&world).await, done(0, 1, 0));
    let french = world.prospect(address).await;
    assert_eq!(french["reading"]["language"], "fr");
    let later = |one: &Value| one["reading"]["checkedAt"].as_str().map(str::to_owned);
    assert!(later(&french) > later(&own));
    let sentence = world.refuses(&french, shortlist).await;
    assert_eq!(
        sentence,
        "The page is in fr, a language your targeting leaves out."
    );
}

#[tokio::test]
async fn one_cited_page_is_found_by_its_id_wherever_it_stands_on_the_list() {
    let mut world = World::new().await;
    world.sites.serve("/salon-roundup", ROUNDUP);
    world.cite(ON_THE_ROUNDUP, 1);
    let page = world.get("cited-pages").await["pages"][0]["pageId"].clone();
    let page = page.as_str().expect("its id").to_owned();
    let check = format!("cited-pages/{page}/check");
    let read = world.post(&check, json!({})).await["check"].clone();
    world.now += Duration::days(100);
    world.cite("https://guides.example.org/top-10-booking", 3);

    let list = world.get("cited-pages").await;
    assert_eq!(list["total"], 1, "it was cited before the asked days");
    assert_ne!(list["pages"][0]["pageId"], page.as_str());
    for beside in ["", "&days=7", "&owner=competitor", "&limit=1&offset=50"] {
        let asked = format!("cited-pages?pageId={page}{beside}");
        let one = world.get(&asked).await;
        assert_eq!(one["total"], 1, "{beside}");
        let [found] = one["pages"].as_array().expect("pages").as_slice() else {
            panic!("one page is asked for: {one}");
        };
        assert_eq!(
            (&found["pageId"], &found["url"], &found["check"]),
            (&json!(page), &json!(ON_THE_ROUNDUP), &read),
            "{beside}"
        );
    }
    for unknown in ["a".repeat(64), "none".to_owned(), String::new()] {
        let nothing = world.get(&format!("cited-pages?pageId={unknown}")).await;
        assert_eq!(
            (&nothing["total"], &nothing["pages"]),
            (&json!(0), &json!([])),
            "{unknown}"
        );
    }
}

#[tokio::test]
async fn a_prospect_on_a_site_that_is_none_is_neither_shortlisted_nor_reopened() {
    let world = World::new().await;
    world.sites.serve("/salon-roundup", ROUNDUP);
    world.sites.serve("/salon-roundup-2", ROUNDUP);
    world.sites.serve("/top-10-booking", FRENCH);
    let addresses = [
        "https://news.example.org/salon-roundup",
        "https://bookfast.example/salon-roundup-2",
        "https://bookings.example.net/top-10-booking",
    ];
    let lines = json!({ "addresses": addresses });
    assert_eq!(world.post("prospects/import", lines).await["added"], 3);
    let mut prospects = Vec::new();
    for address in addresses {
        let prospect = world.prospect(address).await;
        assert_eq!(world.check(&prospect).await["reading"]["state"], "found");
        prospects.push(prospect);
    }
    let (open, shortlist) = (
        json!({ "state": "open" }),
        json!({ "state": "shortlisted" }),
    );

    let org = json!({ "domains": ["example.org"] });
    world.post("outreach/blocked-domains", org.clone()).await;
    let sentence = world.refuses(&prospects[0], open.clone()).await;
    assert_eq!(sentence, "You blocked example.org. Unblock it first.");
    world.competitors(0, &["bookfast.example"]).await;
    let sentence = world.refuses(&prospects[1], shortlist.clone()).await;
    assert_eq!(sentence, "A saved competitor's site. Skip it instead.");
    world.live_at("https://bookings.example.net");
    let sentence = world.refuses(&prospects[2], shortlist.clone()).await;
    assert_eq!(sentence, "Your own site. Skip it instead.");
    let skip = json!({ "state": "skipped", "skipReason": "Our own site" });
    world.change(&prospects[2], skip).await;
    let sentence = world.refuses(&prospects[2], open.clone()).await;
    assert_eq!(sentence, "Your own site. Leave it skipped.");

    world.post("outreach/blocked-domains/unblock", org).await;
    assert_eq!(world.change(&prospects[0], open).await.1["state"], "open");
    assert_eq!(
        world.change(&prospects[0], shortlist).await.1["state"],
        "shortlisted"
    );
}

#[tokio::test]
async fn a_page_cited_or_imported_as_http_is_one_prospect_at_its_https_address() {
    let mut world = World::new().await;
    world.sites.serve("/salon-roundup", ROUNDUP);
    world.cite("http://blog.example.org/salon-roundup", 1);
    let page = world.get("cited-pages?owner=other").await["pages"][0]["pageId"].clone();
    let path = format!("cited-pages/{}/check", page.as_str().expect("its id"));
    let unread = world.post(&path, json!({})).await;
    assert_eq!(unread["check"]["state"], "unreadable");
    assert_eq!(refresh(&world).await, done(1, 0, 0));
    let prospect = world.prospect(ON_THE_ROUNDUP).await;
    assert_eq!(prospect["reading"], Value::Null);
    assert_eq!(world.check(&prospect).await["reading"]["state"], "found");
    let lines = json!({ "addresses": ["http://blog.example.org/salon-roundup"] });
    let imported = world.post("prospects/import", lines).await;
    assert_eq!(
        (&imported["added"], &imported["updated"]),
        (&json!(0), &json!(1))
    );
}

#[tokio::test]
async fn an_empty_project_finds_nothing_and_an_import_works() {
    let world = World::new().await;
    assert_eq!(refresh(&world).await, done(0, 0, 0));
    let lines = json!({ "addresses": ["lists.example.net"] });
    assert_eq!(world.post("prospects/import", lines).await["added"], 1);
}

/// How long a step that has to wait is given to get there.
const A_MOMENT: std::time::Duration = std::time::Duration::from_millis(300);

/// Lets `request` run into the transaction of another one and ends that one then.
async fn while_open<T>(txn: ever_pinler_db::TenantTxn, request: impl Future<Output = T>) -> T {
    let other = async {
        tokio::time::sleep(A_MOMENT).await;
        txn.commit().await.expect("kept");
    };
    let (answer, ()) = tokio::join!(request, other);
    answer
}

#[tokio::test]
async fn a_search_keeps_the_reading_a_check_wrote_while_it_merged() {
    let (mut world, ..) = evidence().await;
    refresh(&world).await;
    let prospect = world.prospect(ON_THE_ROUNDUP).await;
    let read = world
        .check(&world.prospect("https://news.example.net/salons").await)
        .await;
    world.cite(ON_THE_ROUNDUP, 3);
    let id = prospect["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("its id");
    let txn = world.txn().await;
    let reading = serde_json::from_value(read["reading"].clone()).expect("a reading");
    let host = world.host();
    let cx = host.context(&crate::MentionsModule);
    let kept = prospects::keep_reading(&cx, &txn, World::project(), id, reading, None);
    kept.await.expect("a reading").expect("the prospect");
    let refreshed = while_open(txn, refresh(&world)).await;
    assert_eq!(refreshed, done(0, 1, 0));
    let after = world.prospect(ON_THE_ROUNDUP).await;
    assert_eq!(after["reading"], read["reading"]);
    assert_eq!(
        said(&after, "detail"),
        ["Answers cite it for 3 buyer questions"]
    );
}

#[tokio::test]
async fn a_check_keeps_a_reason_added_while_it_read_the_page() {
    let world = World::new().await;
    world.sites.serve("/salon-roundup", ROUNDUP);
    let from = |note: &str| json!({ "addresses": [ON_THE_ROUNDUP], "note": note });
    world
        .post("prospects/import", from("From a newsletter"))
        .await;
    let prospect = world.prospect(ON_THE_ROUNDUP).await;
    let txn = world.txn().await;
    let host = world.host();
    let cx = host.context(&crate::MentionsModule);
    let nobody = crate::domain::prospects::ExcludedSites::default();
    let lines = vec![ON_THE_ROUNDUP.to_owned()];
    let (added, _) =
        crate::domain::prospects::imported(lines, Some("From a podcast"), &[], &nobody);
    let stored = prospects::store(&cx, &txn, World::project(), added).await;
    assert_eq!(stored.expect("a reason").updated, 1);
    let checked = while_open(txn, world.check(&prospect)).await;
    assert_eq!(
        said(&checked, "detail"),
        ["From a newsletter", "From a podcast"]
    );
    assert_eq!(checked["title"], "Best salon apps & tools");
}

#[tokio::test]
async fn leaving_out_prospects_spares_one_shortlisted_meanwhile() {
    let (world, ..) = evidence().await;
    refresh(&world).await;
    let ranked = world.prospect(RANKED).await;
    let id = ranked["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("its id");
    let targeting = json!({ "revision": 0, "skipReasons": ["ranking-list"], "languages": [] });
    world.put("outreach/targeting", targeting).await;
    let txn = world.txn().await;
    let host = world.host();
    let cx = host.context(&crate::MentionsModule);
    let put = prospects::put(&cx, &txn, id, ProspectState::Shortlisted).await;
    put.expect("on the shortlist");
    assert_eq!(while_open(txn, refresh(&world)).await, done(0, 0, 0));
    assert_eq!(world.prospect(RANKED).await["state"], "shortlisted");
}

/// Blocks a site in a transaction that is still open.
async fn blocking(world: &World, sites: &[&str]) -> ever_pinler_db::TenantTxn {
    let txn = world.txn().await;
    let held = settings::hold(&txn, World::project(), world.now).await;
    let held = held.expect("the settings");
    let mut kept = held.blocked_sites.clone();
    kept.extend(sites.iter().map(|&site| site.to_owned()));
    let saved = settings::save_blocked(&txn, &held, kept, world.now).await;
    saved.expect("the blocked sites");
    txn
}

#[tokio::test]
async fn a_search_leaves_out_a_site_blocked_while_it_gathered_prospects() {
    let (world, ..) = evidence().await;
    let txn = blocking(&world, &["example.net"]).await;
    assert_eq!(while_open(txn, refresh(&world)).await, done(3, 0, 0));
    let expected = [
        "https://blocked.example/",
        ON_THE_ROUNDUP,
        "https://directory.example.com/",
    ];
    assert_eq!(addresses(&world.get("prospects").await), expected);
}

#[tokio::test]
async fn two_steps_at_once_keep_every_blocked_site() {
    let world = World::new().await;
    let path = "outreach/blocked-domains";
    let one = |site: &str| json!({ "domains": [site] });
    let txn = blocking(&world, &["old.example.net"]).await;
    let first = while_open(txn, world.post(path, one("new.example.net"))).await;
    let both = json!(["old.example.net", "new.example.net"]);
    assert_eq!(first["domains"], both, "two first blocks at once");
    let txn = blocking(&world, &["last.example.net"]).await;
    let unblock = world.post("outreach/blocked-domains/unblock", one("old.example.net"));
    let kept = while_open(txn, unblock).await;
    assert_eq!(
        kept,
        json!({ "domains": ["new.example.net", "last.example.net"] })
    );
}

#[tokio::test]
async fn a_first_block_keeps_its_site_off_the_shortlist() {
    let world = World::new().await;
    world.sites.serve("/salon-roundup", ROUNDUP);
    let lines = json!({ "addresses": [ON_THE_ROUNDUP] });
    world.post("prospects/import", lines).await;
    let prospect = world.prospect(ON_THE_ROUNDUP).await;
    world.check(&prospect).await;
    let txn = blocking(&world, &["example.org"]).await;
    let sentence = world.refuses(&prospect, json!({ "state": "shortlisted" }));
    let sentence = while_open(txn, sentence).await;
    assert_eq!(sentence, "You blocked example.org. Unblock it first.");
}

#[tokio::test]
async fn two_pages_of_one_site_are_never_on_the_shortlist_together() {
    let world = World::new().await;
    world.sites.serve("/salon-roundup", ROUNDUP);
    world.sites.serve("/salon-roundup-2", ROUNDUP);
    let other = "https://blog.example.org/salon-roundup-2";
    let lines = json!({ "addresses": [ON_THE_ROUNDUP, other] });
    world.post("prospects/import", lines).await;
    let (one, two) = (
        world.prospect(ON_THE_ROUNDUP).await,
        world.prospect(other).await,
    );
    world.check(&one).await;
    world.check(&two).await;
    let shortlist = || json!({ "state": "shortlisted" });
    let (first, second) = tokio::join!(
        world.change(&one, shortlist()),
        world.change(&two, shortlist())
    );
    let mut statuses = [first.0.as_u16(), second.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409]);
    assert_eq!(world.get("prospects").await["counts"]["shortlisted"], 1);
}

fn cited_beside(url: &str, passage: &str) -> CitingPage {
    CitingPage {
        url: url.to_owned(),
        domain: "blog.example.org".to_owned(),
        prompt_id: Uuid::from_u128(1),
        prompt: "Which salon booking app is best?".to_owned(),
        answer_id: Uuid::from_u128(2),
        passage: passage.to_owned(),
        competitors: vec![Uuid::from_u128(3)],
        cited_at: TEST_NOW,
    }
}

#[tokio::test]
async fn a_page_cited_beside_a_competitor_becomes_a_prospect_with_its_question_and_passage() {
    let (mut world, _, _) = evidence().await;
    let known = FakeVisibility::default();
    let (workspace, project) = (World::workspace().id, World::project());
    let figures = Figures {
        visibility: Figure::NONE,
        share_of_voice: Figure::NONE,
        position: Figure::NONE,
        tone: Figure::NONE,
        planned: 0,
        answered: 0,
    };
    known.add(workspace, project, figures);
    let passage = "Rival leads the list\nfor small salons.";
    let long = CitingPage {
        prompt: "Which app ".repeat(200),
        ..cited_beside("https://blog.example.org/long", &"Rival leads ".repeat(200))
    };
    for page in [
        cited_beside(ON_THE_ROUNDUP, passage),
        cited_beside("https://blog.example.org/salon-roundup-2", ""),
        cited_beside("https://slotwise.example.com/own", passage),
        long,
    ] {
        known.add_citing(workspace, project, page);
    }
    world.visibility = Some(known);
    refresh(&world).await;
    let page = world.prospect(ON_THE_ROUNDUP).await;
    let expected = "Cited for \"Which salon booking app is best?\", where the answer says: \"Rival leads the list for small salons.\"";
    assert_eq!(said(&page, "detail"), [expected]);
    assert_eq!(said(&page, "kind"), ["cited"], "one reason for being cited");
    let bare = world
        .prospect("https://blog.example.org/salon-roundup-2")
        .await;
    let expected = "Cited for \"Which salon booking app is best?\", in an answer that names a competitor and not you";
    assert_eq!(said(&bare, "detail"), [expected]);
    let long = world.prospect("https://blog.example.org/long").await;
    let long = said(&long, "detail")[0].chars().count();
    assert!((300..380).contains(&long), "{long} characters");
    let list = world.get("prospects?limit=200").await;
    assert!(!addresses(&list).contains(&"https://slotwise.example.com/own"));
}

/// The filters of a list were read before its page, so the mistake of a filter is the one named when both are wrong.
#[tokio::test]
async fn a_wrong_filter_is_named_before_a_wrong_page() {
    let world = World::new().await;
    let site = "Give host as a site, such as example.com.";
    let pitches = "Give state as draft, approved, sent or skipped.";
    let prospect = "Give prospectId as the id of a prospect.";
    let page = "Page parameter outside supported range.";
    for (path, sentence) in [
        ("prospects?limit=0&host=two%20words", site),
        ("pitches?limit=0&state=lost", pitches),
        ("outreach?limit=0&prospectId=7", prospect),
        ("prospects?limit=0", page),
        ("pitches?limit=0&state=draft", page),
        ("outreach?limit=0", page),
    ] {
        let refused = world.refused(Method::GET, path, None).await;
        assert_eq!(refused, (400, sentence.to_owned()), "{path}");
    }
}
