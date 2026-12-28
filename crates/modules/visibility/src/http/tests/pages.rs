// SPDX-License-Identifier: Apache-2.0
//! The cited pages of a workspace are read within its daily cap and as their sites allow, a gone page says so, and a page
//! that is cited again is read again after 30 days.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode};
use ever_pinler_core::async_trait;
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_crawler::Clock;
use ever_pinler_crawler::pace::LONGEST_PAUSE;
use ever_pinler_jobs::{JobError, JobHandler as _};
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::QueryOrder as _;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::Duration;
use url::Url;

use super::sampling::job;
use super::{Server, server};
use crate::VisibilityModule;
use crate::reading_pages::{READ_PAGES, ReadCitedPages};
use crate::settings;
use crate::tables::answers::{answer, citation, page};
use crate::tables::kinds::ReadState;

const PAGES: [&str; 5] = [
    "https://guide.example.com/salons",
    "https://guide.example.com/old",
    "https://guide.example.com/notes/1",
    "https://away.example.com/list",
    "https://down.example.com/a",
];

/// A page whose site takes the request and never answers it.
const NEVER: &str = "https://stuck.example.com/never";

/// Time that passes only while the reading waits.
#[derive(Default)]
struct Passing(Mutex<std::time::Duration>);

#[async_trait]
impl Clock for Passing {
    fn now(&self) -> std::time::Duration {
        *self.0.lock().expect("the time")
    }

    async fn sleep(&self, how_long: std::time::Duration) {
        *self.0.lock().expect("the time") += how_long;
        tokio::task::yield_now().await;
    }
}

/// The made-up pages, and when each address was asked.
struct Web {
    pages: Recorded,
    clock: Arc<Passing>,
    asked: Mutex<Vec<(String, std::time::Duration)>>,
}

impl Web {
    /// When the addresses that start like this were asked, in their order.
    fn asked(&self, start: &str) -> Vec<std::time::Duration> {
        let asked = self.asked.lock().expect("the requests");
        let fitting = asked.iter().filter(|(url, _)| url.starts_with(start));
        fitting.map(|(_, at)| *at).collect()
    }
}

#[async_trait]
impl Outbound for Web {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let asked = (request.url.to_string(), self.clock.now());
        self.asked.lock().expect("the requests").push(asked);
        if request.url.as_str() == NEVER {
            return std::future::pending().await;
        }
        self.pages.open(request).await
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        self.pages.text_records(name).await
    }
}

impl Server {
    /// A turn of the reading, as its job runs it: how long the job waits for its next one, none when it ended.
    async fn page_turn(&self, web: &Web) -> Option<std::time::Duration> {
        let cx = self.host.context(&VisibilityModule);
        let job = job(READ_PAGES, two_workspaces()[0].id.uuid());
        match ReadCitedPages::by(web.clock.clone()).run(&cx, &job).await {
            Ok(()) => None,
            Err(JobError::NotNow { wait, .. }) => Some(wait),
            Err(error) => panic!("a turn of the reading failed: {error}"),
        }
    }

    /// The stored answer cites these pages and no others, and nothing was read yet.
    async fn cite(&self, pages: &[&str]) {
        let txn = self.txn().await;
        let conn = txn.conn();
        page::Entity::delete_many()
            .exec(conn)
            .await
            .expect("nothing read");
        let cited = citation::Entity::find().one(conn).await;
        let cited = cited.expect("citations").expect("a citation");
        citation::Entity::delete_many()
            .exec(conn)
            .await
            .expect("no citation");
        for (position, url) in (0..).zip(pages) {
            let address = Url::parse(url).expect("an address");
            let mut row: citation::ActiveModel = cited.clone().into();
            row.id = Set(SystemIds.next());
            row.position = Set(position);
            row.url = Set((*url).to_owned());
            row.url_as_returned = Set((*url).to_owned());
            row.page_key = Set(url.trim_start_matches("https://").to_owned());
            row.domain = Set(address.host_str().unwrap_or_default().to_owned());
            row.insert(conn).await.expect("a citation");
        }
        txn.commit().await.expect("committed");
    }

    /// The pages of the workspace, by their address.
    async fn pages(&self) -> Vec<page::Model> {
        let txn = self.txn().await;
        let rows = page::Entity::find()
            .order_by_asc(page::Column::Url)
            .all(txn.conn())
            .await;
        rows.expect("pages")
    }
}

/// The server with these pages on the web, and this many readings a day.
async fn reading(cap: u32) -> (Server, Arc<Web>) {
    let file = include_str!("../../../fixtures/cited-pages.json");
    let web = Arc::new(Web {
        pages: Recorded::from_files(&[file]),
        clock: Arc::default(),
        asked: Mutex::default(),
    });
    let mut server = server().await;
    let name = "PINLER_VISIBILITY_CITED_PAGE_READS_PER_DAY".to_owned();
    let values = HashMap::from([(name, cap.to_string())]);
    let env = Env::from_source(values).declared(&settings::variables());
    server.host = server
        .host
        .outbound(web.clone())
        .env(env.expect("the variables"));
    server.cite(&PAGES).await;
    (server, web)
}

#[tokio::test]
async fn cited_pages_are_kept_as_their_sites_allow_and_a_gone_page_says_so() {
    let (server, web) = reading(500).await;
    assert_eq!(
        server.page_turn(&web).await,
        Some(LONGEST_PAUSE),
        "there may be more, once every site had its pause"
    );
    let kept = server.pages().await;
    let ended: Vec<(&str, ReadState)> = kept
        .iter()
        .map(|page| (page.url.as_str(), page.read_state))
        .collect();
    assert_eq!(
        ended,
        [
            (PAGES[3], ReadState::Failed),
            (PAGES[4], ReadState::Failed),
            (PAGES[2], ReadState::Failed),
            (PAGES[1], ReadState::Gone),
            (PAGES[0], ReadState::Read),
        ],
        "another site, a site in trouble, a page its robots file closes, a gone page, and one that moved"
    );
    let read = &kept[4];
    assert!(
        read.text
            .as_deref()
            .unwrap_or_default()
            .contains("Acme Booking leads the list."),
        "{read:?}"
    );
    assert_eq!(read.author.as_deref(), Some("Ana Wells"));
    for closed in [PAGES[2], "https://elsewhere.example.org", PAGES[4]] {
        assert!(web.asked(closed).is_empty(), "{closed}");
    }

    let path = "/sources/guide.example.com/pages";
    let (status, view) = server.send(&server.owner, Method::GET, path, None).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    let of = |url: &str| -> Value {
        let pages = view["pages"].as_array().expect("pages").iter();
        let mut found = pages.filter(|page| page["url"] == url);
        found.next().expect("the page")["reading"].clone()
    };
    assert_eq!(of(PAGES[1])["state"], "gone", "{view}");
    assert_eq!(of(PAGES[0])["state"], "read", "{view}");
    assert_eq!(of(PAGES[0])["author"], json!("Ana Wells"), "{view}");
}

#[tokio::test]
async fn every_host_on_the_way_to_a_page_is_asked_for_its_rules_and_kept_to() {
    let (server, web) = reading(500).await;
    let (moved, closed) = (PAGES[0], "https://guide.example.com/private-notes");
    let again = "https://www.guide.example.com/salon-apps";
    server.cite(&[moved, closed, again]).await;
    server.page_turn(&web).await;
    let kept = server.pages().await;
    let states: Vec<ReadState> = kept.iter().map(|page| page.read_state).collect();
    assert_eq!(
        states,
        [ReadState::Failed, ReadState::Read, ReadState::Read],
        "the page that moved to a closed part is not read"
    );
    assert!(
        web.asked("https://www.guide.example.com/private")
            .is_empty(),
        "the rules of the host it moved to close it"
    );
    let between = |start: &str| -> Vec<std::time::Duration> {
        let asked = web.asked(start);
        let pairs = asked.windows(2);
        pairs.map(|pair| pair[1].saturating_sub(pair[0])).collect()
    };
    let first = between("https://guide.example.com/");
    assert_eq!(first.len(), 2, "its rules and two pages");
    assert!(
        first.iter().all(|wait| wait.as_secs() >= 1),
        "at most one request a second: {first:?}"
    );
    let second = between("https://www.guide.example.com/");
    assert_eq!(second.len(), 2, "its rules and two pages");
    assert!(
        second[1].as_secs() >= 3,
        "the pause it asks for: {second:?}"
    );
}

#[tokio::test]
async fn a_turn_that_is_cut_off_keeps_the_pages_it_read() {
    let (server, web) = reading(500).await;
    server.cite(&[PAGES[0], NEVER]).await;
    let turn = server.page_turn(&web);
    let kept = async {
        while server.pages().await.is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    let kept = tokio::time::timeout(std::time::Duration::from_secs(60), kept);
    tokio::select! {
        ended = turn => panic!("the turn waits for a page that never answers: {ended:?}"),
        kept = kept => kept.expect("the page that answers is kept beside it"),
    }
    let kept = server.pages().await;
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        (kept[0].url.as_str(), kept[0].read_state),
        (PAGES[0], ReadState::Read)
    );
}

#[tokio::test]
async fn a_page_the_table_refuses_is_noted_and_the_others_are_kept() {
    let (server, web) = reading(3).await;
    let owner = server.database.owner().await.txn().await;
    let owner = owner.expect("a transaction");
    let refuse = "ALTER TABLE visibility_pages ADD CONSTRAINT no_ana CHECK (author <> 'Ana Wells')";
    let done = owner.conn().execute_unprepared(refuse).await;
    done.expect("a table that refuses one page");
    owner.commit().await.expect("committed");
    server.cite(&[PAGES[0], PAGES[1], PAGES[3]]).await;
    server.page_turn(&web).await;
    let kept = server.pages().await;
    let states: Vec<(&str, ReadState)> = kept
        .iter()
        .map(|page| (page.url.as_str(), page.read_state))
        .collect();
    assert_eq!(
        states,
        [
            (PAGES[3], ReadState::Failed),
            (PAGES[1], ReadState::Gone),
            (PAGES[0], ReadState::Failed),
        ]
    );
    let asked = web.asked(PAGES[0]).len();
    let wait = server.page_turn(&web).await;
    assert!(
        wait > Some(LONGEST_PAUSE),
        "it counts for the day: {wait:?}"
    );
    assert_eq!(web.asked(PAGES[0]).len(), asked, "and is not asked again");
}

#[tokio::test]
async fn only_a_page_or_plain_text_is_kept() {
    let (server, web) = reading(500).await;
    let prices = "https://www.guide.example.com/prices.txt";
    let report = "https://www.guide.example.com/report";
    server.cite(&[prices, report]).await;
    server.page_turn(&web).await;
    let kept = server.pages().await;
    let ended: Vec<(&str, ReadState, Option<&str>)> = kept
        .iter()
        .map(|page| (page.url.as_str(), page.read_state, page.text.as_deref()))
        .collect();
    let text = "Basic: 10 euros a month.\n\nPlus: 20 euros a month.";
    assert_eq!(
        ended,
        [
            (prices, ReadState::Read, Some(text)),
            (report, ReadState::Failed, None),
        ]
    );
}

#[tokio::test]
async fn the_cap_of_a_day_holds_and_a_page_cited_again_is_read_again_after_30_days() {
    let (server, web) = reading(2).await;
    let clock = server.host.clock();
    let read = async || server.pages().await.len();
    assert_eq!(server.page_turn(&web).await, Some(LONGEST_PAUSE));
    assert_eq!(read().await, 2);
    let wait = server.page_turn(&web).await.expect("the next day");
    assert_eq!(read().await, 2, "the cap of the day holds");
    clock.advance(Duration::try_from(wait).expect("a wait"));
    for _ in 0..2 {
        server.page_turn(&web).await;
    }
    assert_eq!(read().await, 4, "and starts again at midnight");
    clock.advance(Duration::days(1));
    for _ in 0..2 {
        server.page_turn(&web).await;
    }
    assert_eq!(read().await, 5);

    clock.advance(Duration::days(29));
    assert_eq!(server.page_turn(&web).await, None, "no answer for 30 days");
    let txn = server.txn().await;
    let again = TEST_NOW + Duration::days(30);
    answer::Entity::update_many()
        .col_expr(answer::Column::ReceivedAt, Expr::value(again))
        .exec(txn.conn())
        .await
        .expect("cited again");
    txn.commit().await.expect("committed");
    clock.advance(Duration::days(2));
    server.page_turn(&web).await;
    let kept = server.pages().await;
    let late = kept.iter().filter(|page| page.read_at > Some(again));
    assert_eq!(late.count(), 2, "{kept:?}");

    let txn = server.txn().await;
    let gone = citation::Entity::delete_many().exec(txn.conn()).await;
    gone.expect("no citation");
    txn.commit().await.expect("committed");
    clock.advance(Duration::days(1));
    server.page_turn(&web).await;
    assert_eq!(read().await, 0, "a page nobody cites is not kept");
}
