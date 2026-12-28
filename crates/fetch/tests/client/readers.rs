// SPDX-License-Identifier: Apache-2.0
//! The readers of other people's pages over the real client: the one of the free tools and audits, the one that crawls
//! whole sites, and the one that reads a single page on record. Neither the address a person enters nor a site that
//! leads on brings them inside a network.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ever_pinler_audit_rule_api::{FoundBy, Outcome, Page, Trouble};
use ever_pinler_core::async_trait;
use ever_pinler_crawler::scope::Scope;
use ever_pinler_crawler::{Crawler, Manners, Speed};
use ever_pinler_fetch::{Client, Outbound, OutboundError, Reason};
use ever_pinler_page_reader::one_page::{self, OnePage};
use ever_pinler_page_reader::{Budget, Failure, Limits, PAGE, Reader, Site, Waits};
use ever_pinler_plugin_api::outbound::{BodyReader, HttpRequest, HttpStream};
use url::{Host, Url};

use crate::inside::{Inside, twenty};
use crate::support::{Names, SETTINGS, client};

/// The site of somebody who wants the readers inside. Its pages lead there.
const FRONT: &str = "front.inside.example";

/// The internet as the readers see it. The robots files let them read everything and the front leads to one address;
/// for every other page the real client is asked.
struct Hostile {
    leads_to: Url,
    client: Client,
    refused: Mutex<Vec<Option<Reason>>>,
}

struct NoBody;

#[async_trait]
impl BodyReader for NoBody {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(None)
    }
}

impl Hostile {
    fn around(one: &Inside, leads_to: &Url) -> Arc<Self> {
        Arc::new(Self {
            leads_to: leads_to.clone(),
            client: client_for(one, leads_to),
            refused: Mutex::default(),
        })
    }

    /// Why the real client refused each request it was asked, in their order.
    fn refused(&self) -> Vec<Option<Reason>> {
        self.refused.lock().expect("a lock").clone()
    }
}

#[async_trait]
impl Outbound for Hostile {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let answer = |status, headers| HttpStream {
            status,
            url: request.url.clone(),
            headers,
            body: Box::new(NoBody),
        };
        if request.url.path() == "/robots.txt" {
            return Ok(answer(404, Vec::new()));
        }
        if request.url.host_str() == Some(FRONT) {
            let place = ("location".to_owned(), self.leads_to.to_string());
            return Ok(answer(302, vec![place]));
        }
        let answer = self.client.open(request).await;
        let reason = answer.as_ref().err().map(|error| error.reason);
        self.refused.lock().expect("a lock").push(reason);
        answer
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        self.client.text_records(name).await
    }
}

/// The real client, for which the name of the address leads inside.
fn client_for(one: &Inside, address: &Url) -> Client {
    let known: Vec<String> = one.last().iter().map(ToString::to_string).collect();
    let known = known.join(" ");
    let name = address.host_str().expect("a host");
    client(SETTINGS, Names::of(&[(name, &[known.as_str()])]))
}

/// Reads a page of a site as the free tools and the audits do.
async fn read(web: Arc<dyn Outbound>, site: &str, page: &Url) -> Failure {
    let reader = Reader::new(web, Arc::new(Waits::from_now()));
    let limits = Limits {
        time: Duration::from_secs(90),
        requests: 10,
        bytes: 1_000_000,
    };
    let budget = Budget::new(&reader, limits);
    let mut pages = Site::new(site.to_owned(), &budget);
    let read = pages.read(page, PAGE).await;
    read.expect_err("nothing is read")
}

/// Visits a page of a site as a crawl does.
async fn visit(web: Arc<dyn Outbound>, site: &str, page: &Url) -> Page {
    let scope = Scope::of_host(site).with_names_below(true);
    let manners = Manners::named("EverPinler/0.1", "EverPinler");
    let clock = Arc::new(Waits::from_now());
    let speed = Speed {
        parallel: 1,
        pause_ms: 0,
    };
    let crawler = Crawler::new(web, clock, scope, manners, speed);
    crawler
        .visit(page.clone(), FoundBy::Start, None, &|_| true)
        .await
}

const NOT_PUBLIC: Failure = Failure::NoAnswer(Reason::AddressNotPublic);

#[tokio::test]
async fn no_reader_takes_an_address_that_leads_inside() {
    for one in twenty() {
        let page: Url = one.address.parse().expect("an address");
        let site = page.host_str().expect("a host");
        // The robots file is the first request, so nothing at all is sent.
        let read_at_once = read(Arc::new(client_for(&one, &page)), site, &page).await;
        assert_eq!(read_at_once, NOT_PUBLIC, "{}", one.address);
        let visited = visit(Arc::new(client_for(&one, &page)), site, &page).await;
        assert_eq!(
            visited.trouble,
            Some(Trouble::NotAllowed),
            "{}",
            one.address
        );

        // The name was somewhere else for the robots file, and is looked up again for the page.
        let web = Hostile::around(&one, &page);
        assert_eq!(
            read(web.clone(), site, &page).await,
            NOT_PUBLIC,
            "{}",
            one.address
        );
        let visited = visit(web.clone(), site, &page).await;
        assert_eq!(
            visited.trouble,
            Some(Trouble::NotAllowed),
            "{}",
            one.address
        );
        let twice = [Some(Reason::AddressNotPublic); 2];
        assert_eq!(web.refused(), twice, "{}", one.address);
    }
}

#[tokio::test]
async fn no_reader_follows_a_site_that_leads_inside() {
    let front: Url = format!("https://{FRONT}/").parse().expect("an address");
    for one in twenty() {
        let inside: Url = one.address.parse().expect("an address");
        let web = Hostile::around(&one, &inside);
        let read = read(web.clone(), "inside.example", &front).await;
        let visited = visit(web.clone(), "inside.example", &front).await;
        if matches!(inside.host(), Some(Host::Domain(_))) {
            // A name of the same site: the client looks where it leads.
            assert_eq!(read, NOT_PUBLIC, "{}", one.address);
            assert_eq!(
                visited.trouble,
                Some(Trouble::NotAllowed),
                "{}",
                one.address
            );
            let twice = [Some(Reason::AddressNotPublic); 2];
            assert_eq!(web.refused(), twice, "{}", one.address);
        } else {
            // Another site: nobody is asked at all.
            assert_eq!(read, Failure::OtherSite(inside), "{}", one.address);
            assert_eq!(visited.outcome, Outcome::LeadsAway, "{}", one.address);
            assert!(web.refused().is_empty(), "{}", one.address);
        }
    }
}

#[tokio::test]
async fn no_page_on_record_is_read_from_inside() {
    for one in twenty() {
        let inside: Url = one.address.parse().expect("an address");
        let web = Hostile::around(&one, &inside);
        let read = one_page::read(&*web, &one.address, &one.address).await;
        assert_eq!(read, OnePage::Unreadable, "{}", one.address);
        let once = [Some(Reason::AddressNotPublic)];
        assert_eq!(web.refused(), once, "{}", one.address);

        // The page on record leads there. Only a name of the same site is asked for, and refused.
        let web = Hostile::around(&one, &inside);
        let front = format!("https://{FRONT}/");
        let read = one_page::read(&*web, &front, "https://inside.example/").await;
        assert_eq!(read, OnePage::Unreadable, "{}", one.address);
        let is_name = matches!(inside.host(), Some(Host::Domain(_)));
        let refused: &[_] = if is_name { &once } else { &[] };
        assert_eq!(web.refused(), refused, "{}", one.address);
    }
}
