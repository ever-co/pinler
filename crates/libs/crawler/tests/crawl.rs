// SPDX-License-Identifier: Apache-2.0
//! Crawls of the made-up web.

mod web;

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_audit_rule_api::{FoundBy, ListKind, Outcome, Page, Trouble};
use ever_pinler_crawler::scope::Scope;
use ever_pinler_crawler::{Begun, Crawler, Frontier, Limits, Speed, Start};
use ever_pinler_plugin_api::outbound::Reason;
use flate2::Compression;
use flate2::write::GzEncoder;
use web::{FAST, MadeUpClock, ROUND_TIME, Reply, Web, crawler, shop_number, shop_page, url};

const SHOP_PAGES: u32 = 3_000;

#[expect(clippy::expect_used, reason = "packing into memory does not fail")]
fn sitemap(addresses: &[String]) -> Vec<u8> {
    let entries: Vec<String> = addresses
        .iter()
        .map(|address| format!("<url><loc>{address}</loc><lastmod>2026-12-01</lastmod></url>"))
        .collect();
    let entries = entries.concat();
    let xml = format!(
        "<?xml version=\"1.0\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{entries}</urlset>"
    );
    let mut packed = GzEncoder::new(Vec::new(), Compression::default());
    packed.write_all(xml.as_bytes()).expect("packed");
    packed.finish().expect("packed")
}

/// The shop and everything strange around it.
fn shop(path: &str) -> Reply {
    if let Some(number) = shop_number(&url(&format!("https://shop.test{path}"))) {
        if number < SHOP_PAGES {
            return Reply::html(shop_page(number, SHOP_PAGES, 3));
        }
        return Reply::status(404);
    }
    match path {
        "/" => Reply::html(
            "<title>Shop</title><a href=/p/0>Products</a><a href=/old>Old</a><a href=/loop-a>Loop</a>\
             <a href=/chain/0>Chain</a><a href=/calendar/0>Calendar</a><a href=/private/plans>Plans</a>\
             <a href=https://other.test/>Partner</a><a href=/away>Away</a><a href=https://slow.shop.test/>Slow</a>\
             <a href=https://dead.shop.test/>Dead</a><a href=/huge>Huge</a><a href=/report.pdf>Report</a>\
             <a href=/busy>Busy</a><a href=/gone>Gone</a><a href=/nofollow rel=nofollow>Hidden</a>",
        ),
        "/robots.txt" => Reply::with_type(
            200,
            "text/plain",
            b"User-agent: *\nDisallow: /private\nSitemap: https://shop.test/sitemaps.xml\n"
                .to_vec(),
        ),
        "/sitemaps.xml" => Reply::with_type(
            200,
            "application/xml",
            b"<sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\
              <sitemap><loc>https://shop.test/pages.xml.gz</loc></sitemap>\
              <sitemap><loc>https://other.test/pages.xml</loc></sitemap></sitemapindex>"
                .to_vec(),
        ),
        "/pages.xml.gz" => {
            let mut addresses: Vec<String> = (1..=5)
                .map(|n| format!("https://shop.test/orphan/{n}"))
                .collect();
            addresses.push("https://shop.test/p/1".to_owned());
            addresses.push("https://other.test/page".to_owned());
            Reply::with_type(200, "application/gzip", sitemap(&addresses))
        }
        "/old" => Reply::redirect(301, "/older"),
        "/older" => Reply::redirect(302, "https://shop.test/p/0"),
        "/loop-a" => Reply::redirect(301, "/loop-b"),
        "/loop-b" => Reply::redirect(301, "/loop-a"),
        "/away" => Reply::redirect(301, "https://other.test/"),
        "/huge" => Reply::Endless,
        "/report.pdf" => Reply::with_type(200, "application/pdf", vec![1; 1000]),
        "/gone" => Reply::status(410),
        "/nofollow" => Reply::html("<title>Hidden</title>"),
        _ => strange(path),
    }
}

fn strange(path: &str) -> Reply {
    if let Some(step) = path
        .strip_prefix("/chain/")
        .and_then(|n| n.parse::<u32>().ok())
    {
        return Reply::redirect(301, &format!("/chain/{}", step + 1));
    }
    if let Some(day) = path
        .strip_prefix("/calendar/")
        .and_then(|n| n.parse::<u32>().ok())
    {
        let html = format!(
            "<title>Day {day}</title><a href=/calendar/{}>Next day</a>",
            day + 1
        );
        return Reply::html(html);
    }
    if let Some(n) = path.strip_prefix("/orphan/") {
        return Reply::html(format!("<title>Orphan {n}</title><p>Nobody links here."));
    }
    Reply::status(404)
}

struct World {
    clock: Arc<MadeUpClock>,
    web: Arc<Web>,
}

/// A web in which a page that answers busy once answers on the second ask. The shop is `shop.test`, with the names
/// below it, `other.test` is another site.
fn world() -> World {
    let clock = Arc::new(MadeUpClock::default());
    let busy_asked = std::sync::atomic::AtomicBool::new(false);
    let web = Web::new(clock.clone())
        .site("shop.test", move |asked| {
            if asked.path() == "/busy" {
                let was_asked = busy_asked.swap(true, std::sync::atomic::Ordering::SeqCst);
                if was_asked {
                    return Reply::html("<title>Busy no more</title>");
                }
                return Reply::status(429).header("retry-after", "5");
            }
            shop(asked.path())
        })
        .site("other.test", |_| Reply::html("<title>Other</title>"))
        .site("slow.shop.test", |_| {
            Reply::Slow(Duration::from_secs(60), Box::new(Reply::html("late")))
        })
        .site("dead.shop.test", |_| {
            Reply::Fails(Reason::ConnectionRefused)
        });
    World {
        clock,
        web: Arc::new(web),
    }
}

fn shop_scope() -> Scope {
    Scope::of_host("shop.test").with_names_below(true)
}

fn start(limits: Limits) -> Start {
    Start {
        addresses: vec![url("https://shop.test/")],
        sitemaps: Vec::new(),
        reads_sitemaps: true,
        sitemaps_for_at_most: ROUND_TIME,
        limits,
    }
}

async fn crawl_all(crawler: &Crawler, begun: &mut Begun) -> Vec<Page> {
    let mut pages = Vec::new();
    loop {
        let round = crawler.walk(&mut begun.frontier, 50, ROUND_TIME).await;
        if round.is_empty() {
            return pages;
        }
        pages.extend(round);
    }
}

fn by_path(pages: &[Page]) -> HashMap<String, &Page> {
    pages
        .iter()
        .map(|page| {
            let is_shop = page.asked.host_str() == Some("shop.test");
            let from = if is_shop {
                url::Position::BeforePath
            } else {
                url::Position::BeforeScheme
            };
            (page.asked[from..].to_owned(), page)
        })
        .collect()
}

#[expect(clippy::panic, reason = "a test stops on a page the crawl missed")]
fn page<'a>(pages: &HashMap<String, &'a Page>, path: &str) -> &'a Page {
    pages
        .get(path)
        .copied()
        .unwrap_or_else(|| panic!("{path} was read"))
}

#[tokio::test]
async fn a_site_of_thousands_of_pages_is_read_with_its_traps() {
    let world = world();
    let crawler = crawler(&world.web, &world.clock, shop_scope(), FAST);
    let limits = Limits {
        most_pages: 4_000,
        deepest: 30,
        follows_nofollow: false,
    };
    let mut begun = crawler.begin(&start(limits)).await;
    let pages = crawl_all(&crawler, &mut begun).await;
    let read = by_path(&pages);

    let products = pages
        .iter()
        .filter(|page| shop_number(&page.asked).is_some());
    assert_eq!(products.count(), SHOP_PAGES as usize, "every product once");
    assert_eq!(read.len(), pages.len(), "no address twice");
    assert!(pages.len() < 4_000, "the crawl ended by itself");

    let chained = page(&read, "/old");
    assert_eq!(chained.outcome, Outcome::Redirected);
    let hops: Vec<(&str, u16)> = chained
        .redirects
        .iter()
        .map(|hop| (hop.address.path(), hop.status))
        .collect();
    assert_eq!(hops, [("/old", 301), ("/older", 302)]);
    assert_eq!(chained.leads_to.as_deref(), Some("https://shop.test/p/0"));
    assert_eq!(
        chained.address.path(),
        "/older",
        "the last address that answered"
    );
    let looped = page(&read, "/loop-a");
    assert_eq!(looped.leads_to.as_deref(), Some("https://shop.test/loop-a"));

    assert_eq!(looped.outcome, Outcome::RedirectLoop);
    assert_eq!(page(&read, "/chain/0").outcome, Outcome::TooManyRedirects);
    assert_eq!(page(&read, "/chain/0").redirects.len(), 6);
    assert_eq!(page(&read, "/away").outcome, Outcome::LeadsAway);
    assert_eq!(
        page(&read, "/private/plans").outcome,
        Outcome::RobotsRefused
    );
    assert_eq!(page(&read, "/report.pdf").outcome, Outcome::NotHtml);
    assert_eq!(page(&read, "/gone").outcome, Outcome::Refused);
    assert_eq!(page(&read, "/busy").outcome, Outcome::Read);
    assert!(
        !read.contains_key("/nofollow"),
        "a nofollow link is not followed"
    );

    let huge = page(&read, "/huge").answer.as_ref().expect("an answer");
    assert!(huge.is_cut);
    assert_eq!(huge.bytes, 256 * 1024);

    let slow = pages
        .iter()
        .find(|page| page.asked.host_str() == Some("slow.shop.test"));
    assert_eq!(slow.and_then(|page| page.trouble), Some(Trouble::TooSlow));
    let dead = pages
        .iter()
        .find(|page| page.asked.host_str() == Some("dead.shop.test"));
    assert_eq!(
        dead.and_then(|page| page.trouble),
        Some(Trouble::NotReached)
    );

    let calendar = pages
        .iter()
        .filter(|page| page.asked.path().starts_with("/calendar/"));
    let deepest = calendar.filter_map(|page| page.depth).max();
    assert_eq!(deepest, Some(30), "the trap ends at the deepest page");
    assert!(begun.frontier.is_cut());

    let orphan = page(&read, "/orphan/3");
    assert_eq!(
        (orphan.found_by, orphan.depth, orphan.listed),
        (FoundBy::Sitemap, None, true)
    );
    assert!(page(&read, "/p/1").listed);
    assert!(!page(&read, "/p/2").listed);

    let product = page(&read, "/p/5").document.as_ref().expect("a document");
    assert_eq!(product.titles, ["Product 5"]);
    assert_eq!(page(&read, "/p/5").depth, Some(2));
}

#[tokio::test]
async fn it_never_leaves_the_site_and_names_itself() {
    let world = world();
    let crawler = crawler(&world.web, &world.clock, shop_scope(), FAST);
    let mut begun = crawler.begin(&start(Limits::default())).await;
    crawl_all(&crawler, &mut begun).await;
    let seen = world.web.seen();
    assert!(!seen.is_empty());
    for request in &seen {
        let host = request.url.host_str().unwrap_or_default();
        assert!(
            host == "shop.test" || host.ends_with(".shop.test"),
            "{} was asked",
            request.url
        );
        assert_eq!(request.agent, web::AGENT);
    }
    assert_eq!(
        world.web.asked("https://shop.test/robots.txt"),
        1,
        "the rules are read once"
    );
    assert_eq!(world.web.asked("https://shop.test/private/plans"), 0);
    assert_eq!(
        world.web.asked("https://shop.test/busy"),
        2,
        "a busy page is asked once more"
    );
}

#[tokio::test]
async fn sitemaps_are_read_with_their_index() {
    let world = world();
    let crawler = crawler(&world.web, &world.clock, shop_scope(), FAST);
    let begun = crawler.begin(&start(Limits::default())).await;
    let robots = begun.robots.expect("the rules were read");
    assert_eq!(robots.sitemaps, ["https://shop.test/sitemaps.xml"]);
    let lists: Vec<(&str, Option<ListKind>, u32, u32)> = begun
        .sitemaps
        .lists
        .iter()
        .map(|list| (list.address.as_str(), list.kind, list.entries, list.outside))
        .collect();
    assert_eq!(
        lists,
        [
            (
                "https://shop.test/sitemaps.xml",
                Some(ListKind::Lists),
                2,
                1
            ),
            (
                "https://shop.test/pages.xml.gz",
                Some(ListKind::Pages),
                7,
                1
            ),
        ]
    );
    assert_eq!(begun.sitemaps.entries, 6);
    assert!(begun.sitemaps.is_complete);
}

#[tokio::test]
async fn one_page_a_second_is_one_page_a_second() {
    let world = world();
    let crawler = crawler(&world.web, &world.clock, shop_scope(), Speed::GENTLE);
    let limits = Limits {
        most_pages: 20,
        ..Limits::default()
    };
    let mut begun = crawler.begin(&start(limits)).await;
    let pages = crawl_all(&crawler, &mut begun).await;
    assert_eq!(pages.len(), 20);
    assert_eq!(world.web.most_at_once("shop.test"), 1);
    let times: Vec<Duration> = world
        .web
        .seen()
        .iter()
        .filter(|seen| seen.url.host_str() == Some("shop.test"))
        .map(|seen| seen.at)
        .collect();
    for pair in times.windows(2) {
        assert!(
            pair[1].saturating_sub(pair[0]) >= Duration::from_millis(995),
            "{pair:?}"
        );
    }
}

#[tokio::test]
async fn a_crawl_goes_on_where_it_stopped() {
    let world = world();
    let limits = Limits {
        most_pages: 300,
        ..Limits::default()
    };
    let first = crawler(&world.web, &world.clock, shop_scope(), FAST);
    let mut begun = first.begin(&start(limits)).await;
    let mut pages = first.walk(&mut begun.frontier, 40, ROUND_TIME).await;
    let saved = serde_json::to_string(&begun.frontier).expect("saved");
    drop(first);

    let again = crawler(&world.web, &world.clock, shop_scope(), FAST);
    let mut frontier: Frontier = serde_json::from_str(&saved).expect("read again");
    loop {
        let round = again.walk(&mut frontier, 40, ROUND_TIME).await;
        if round.is_empty() {
            break;
        }
        pages.extend(round);
    }
    assert_eq!(pages.len(), 300);
    assert_eq!(by_path(&pages).len(), 300, "no page twice");
}

#[tokio::test]
async fn a_round_takes_no_address_after_its_time() {
    let clock = Arc::new(MadeUpClock::default());
    let web = Web::new(clock.clone()).site("plain.test", |asked| {
        if asked.path() == "/" {
            return Reply::html("<a href=/p/0>All</a>");
        }
        match shop_number(asked) {
            Some(number) if number < 1_000 => Reply::html(shop_page(number, 1_000, 3)),
            _ => Reply::status(404),
        }
    });
    let web = Arc::new(web);
    let crawler = crawler(&web, &clock, Scope::of_host("plain.test"), Speed::GENTLE);
    let start = Start {
        addresses: vec![url("https://plain.test/")],
        sitemaps: Vec::new(),
        reads_sitemaps: false,
        sitemaps_for_at_most: ROUND_TIME,
        limits: Limits {
            most_pages: 100,
            ..Limits::default()
        },
    };
    let mut begun = crawler.begin(&start).await;
    let first = crawler
        .walk(&mut begun.frontier, 100, Duration::from_secs(10))
        .await;
    assert!(
        (9..=11).contains(&first.len()),
        "one page a second for ten seconds: {}",
        first.len()
    );
    assert!(
        !begun.frontier.is_empty(),
        "the rest waits for the next round"
    );
    let next = crawler
        .walk(&mut begun.frontier, 100, Duration::from_secs(10))
        .await;
    assert!((9..=11).contains(&next.len()), "{}", next.len());
    let asked: std::collections::HashSet<&url::Url> =
        first.iter().chain(&next).map(|page| &page.asked).collect();
    assert_eq!(asked.len(), first.len() + next.len(), "no page twice");
}

#[tokio::test]
async fn sitemaps_are_read_whatever_pages_the_crawl_includes() {
    let world = world();
    let scope = shop_scope().including(&["/orphan/*"]);
    let crawler = crawler(&world.web, &world.clock, scope, FAST);
    let begun = crawler.begin(&start(Limits::default())).await;
    let lists: Vec<(&str, u32, u32)> = begun
        .sitemaps
        .lists
        .iter()
        .map(|list| (list.address.path(), list.entries, list.outside))
        .collect();
    assert_eq!(lists, [("/sitemaps.xml", 2, 1), ("/pages.xml.gz", 7, 2)]);
    assert_eq!(begun.sitemaps.entries, 5, "only the pages it includes");
    assert!(begun.sitemaps.is_complete);
}

#[tokio::test]
async fn sitemaps_are_read_no_further_than_the_crawl_reads() {
    let world = world();
    let crawler = crawler(&world.web, &world.clock, shop_scope(), FAST);
    let limits = Limits {
        most_pages: 3,
        ..Limits::default()
    };
    let begun = crawler.begin(&start(limits)).await;
    assert_eq!(begun.sitemaps.entries, 3);
    assert!(begun.sitemaps.is_full);
    assert!(!begun.sitemaps.is_complete);
    assert!(begun.frontier.is_cut());
    let saved = serde_json::to_string(&begun.frontier).expect("saved");
    assert!(saved.len() < 1_000, "{saved}");
}

#[tokio::test]
async fn addresses_the_crawl_leaves_out_use_none_of_its_pages() {
    let clock = Arc::new(MadeUpClock::default());
    let web = Web::new(clock.clone()).site("canon.test", |asked| match asked.path() {
        "/" => Reply::html(
            "<title>Home</title><link rel=canonical href=/private/home>\
             <link rel=alternate hreflang=de href=/private/de><a href=/a>A</a><a href=/private/b>B</a>",
        ),
        "/a" => Reply::html("<title>A</title>"),
        _ => Reply::status(404),
    });
    let web = Arc::new(web);
    let scope = Scope::of_host("canon.test").excluding(&["/private/*"]);
    let crawler = crawler(&web, &clock, scope, FAST);
    let start = Start {
        addresses: vec![url("https://canon.test/")],
        sitemaps: Vec::new(),
        reads_sitemaps: false,
        sitemaps_for_at_most: ROUND_TIME,
        limits: Limits::default(),
    };
    let mut begun = crawler.begin(&start).await;
    let pages = crawl_all(&crawler, &mut begun).await;
    let paths: Vec<&str> = pages.iter().map(|page| page.asked.path()).collect();
    assert_eq!(paths, ["/", "/a"]);
    assert!(pages.iter().all(|page| page.outcome == Outcome::Read));
    assert_eq!(web.asked("https://canon.test/private/home"), 0);
}

#[tokio::test]
async fn sitemaps_are_read_no_longer_than_their_time() {
    let world = world();
    let crawler = crawler(&world.web, &world.clock, shop_scope(), Speed::GENTLE);
    let start = Start {
        sitemaps_for_at_most: Duration::from_millis(500),
        ..start(Limits::default())
    };
    let begun = crawler.begin(&start).await;
    let lists: Vec<&str> = begun
        .sitemaps
        .lists
        .iter()
        .map(|list| list.address.path())
        .collect();
    assert_eq!(
        lists,
        ["/sitemaps.xml"],
        "the index is read, its sitemap waits"
    );
    assert!(!begun.sitemaps.is_complete);
}

/// A site that moved its pages to `www.`, whose file of rules closes a part and asks for four seconds between two
/// requests. The file of `docs.` closes all of it.
fn moved_site(clock: &Arc<MadeUpClock>) -> Arc<Web> {
    let rules = |text: &str| Reply::with_type(200, "text/plain", text.as_bytes().to_vec());
    let web = Web::new(clock.clone())
        .site("notes.test", move |asked| match asked.path() {
            "/robots.txt" => rules("User-agent: *\nAllow: /\n"),
            "/manual" => Reply::redirect(302, "https://docs.notes.test/manual"),
            path => Reply::redirect(301, &format!("https://www.notes.test{path}")),
        })
        .site("www.notes.test", move |asked| match asked.path() {
            "/robots.txt" => rules("User-agent: EverPinler\nDisallow: /closed\nCrawl-delay: 4\n"),
            "/page" => {
                Reply::with_type(200, "text/html; charset=iso-8859-1", b"<p>Caf\xe9".to_vec())
            }
            "/list.txt" => Reply::with_type(200, "text/plain; charset=utf-8", b"One\nTwo".to_vec()),
            "/report" => Reply::with_type(200, "application/pdf", vec![0; 4096]),
            "/closed" => Reply::html("<p>Not for crawlers"),
            _ => Reply::status(404),
        })
        .site("docs.notes.test", move |asked| match asked.path() {
            "/robots.txt" => rules("User-agent: *\nDisallow: /\n"),
            _ => Reply::html("<p>Not for crawlers"),
        });
    Arc::new(web)
}

#[tokio::test]
async fn the_text_of_a_page_is_read_by_the_rules_of_every_host_on_its_way() {
    let clock = Arc::new(MadeUpClock::default());
    let web = moved_site(&clock);
    let scope = Scope::of_host("notes.test").with_names_below(true);
    let crawler = crawler(&web, &clock, scope, Speed::GENTLE);
    let mut ended = Vec::new();
    for path in [
        "/page",
        "/list.txt",
        "/report",
        "/closed",
        "/manual",
        "/gone",
    ] {
        let (page, source) = crawler
            .source(url(&format!("https://notes.test{path}")))
            .await;
        assert_eq!(page.document, None, "{path}: only its text is asked for");
        let text = source.map(|source| (source.text, source.is_html));
        ended.push((path, page.outcome, text));
    }
    let text = |text: &str, is_html| Some((text.to_owned(), is_html));
    assert_eq!(
        ended,
        [
            ("/page", Outcome::Read, text("<p>Café", true)),
            ("/list.txt", Outcome::Read, text("One\nTwo", false)),
            ("/report", Outcome::NotHtml, None),
            ("/closed", Outcome::RobotsRefused, None),
            ("/manual", Outcome::RobotsRefused, None),
            ("/gone", Outcome::Refused, None),
        ]
    );
    for closed in [
        "https://www.notes.test/closed",
        "https://docs.notes.test/manual",
    ] {
        assert_eq!(web.asked(closed), 0, "{closed} is closed to crawlers");
    }

    let seen = web.seen();
    let of = |host: &str| -> Vec<Duration> {
        let asked = seen.iter().filter(|one| one.url.host_str() == Some(host));
        asked.map(|one| one.at).collect()
    };
    for pair in of("notes.test").windows(2) {
        assert!(
            pair[1].saturating_sub(pair[0]) >= Duration::from_millis(995),
            "{pair:?}"
        );
    }
    let slow = of("www.notes.test");
    assert_eq!(slow.len(), 5, "its file, three pages and one that is gone");
    for pair in slow[1..].windows(2) {
        assert!(
            pair[1].saturating_sub(pair[0]) >= Duration::from_secs(4),
            "the pause the site asked for: {pair:?}"
        );
    }
}

#[tokio::test]
async fn a_crawl_of_facts_reads_no_plain_text() {
    let clock = Arc::new(MadeUpClock::default());
    let web = Web::new(clock.clone()).site("plain.test", |asked| match asked.path() {
        "/robots.txt" => Reply::status(404),
        _ => Reply::with_type(200, "text/plain", b"One".to_vec()),
    });
    let web = Arc::new(web);
    let crawler = crawler(&web, &clock, Scope::of_host("plain.test"), FAST);
    let page = url("https://plain.test/a");
    let page = crawler.visit(page, FoundBy::Start, None, &|_| true).await;
    assert_eq!(page.outcome, Outcome::NotHtml);
}
