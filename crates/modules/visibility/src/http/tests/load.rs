// SPDX-License-Identifier: Apache-2.0
//! The pages of the section over many answers. Every run takes one day, 3,000 answers, and proves which figures come from
//! the day tables alone: they stay the same once the answers are gone. With `PINLER_LOAD_DAYS=334` in the environment of the
//! build it takes a million answers, prints how long each page takes, and holds the figures to 300 ms at the 95th
//! percentile.

use std::time::{Duration as Took, Instant};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ConnectionTrait as _;
use sea_orm::entity::prelude::*;
use time::Duration;

use super::{Server, VisibilityModule, server, the_brand};
use crate::domain::caps::day_of;
use crate::tables::answers::answer;

const FILL: &str = include_str!("load/fill.sql");
const DAYS: Option<&str> = option_env!("PINLER_LOAD_DAYS");
/// What the figures may take over a million answers, and how often each page is asked for then.
const LIMIT: Took = Took::from_millis(300);
const TIMES: usize = 40;

/// The pages that say figures. They read the day tables only.
const FIGURES: [&str; 7] = [
    "/overview?",
    "/trend?measure=visibility&",
    "/trend?measure=shareOfVoice&",
    "/trend?measure=position&",
    "/breakdown?by=prompt&",
    "/breakdown?by=tag&",
    "/breakdown?by=engine&",
];
/// The pages that also show answers, passages or pages.
const OTHERS: [&str; 9] = [
    "/tone?",
    "/statements?",
    "/sources?",
    "/sources/channels?",
    "/sources/changes?",
    "/searches?",
    "/gaps?",
    "/answers?",
    "/answers?text=praised%20for%20its%20text&",
];

/// The answer to one page, and how long it took.
async fn page(server: &Server, path: &str) -> (Took, String) {
    let uri = format!("/v1/projects/{}/visibility{path}days=30", server.project);
    let request = Request::builder().uri(uri).body(Body::empty());
    let begin = Instant::now();
    let answer = server
        .host
        .send(
            &VisibilityModule,
            Some(&server.owner),
            request.expect("a request"),
        )
        .await;
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 5_000_000).await;
    let took = begin.elapsed();
    let body = String::from_utf8(body.expect("a body").to_vec()).expect("text");
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    (took, body)
}

/// The middle and the 95th percentile of a page.
async fn timed(server: &Server, path: &str) -> (Took, Took) {
    let mut took = Vec::new();
    for _ in 0..TIMES {
        took.push(page(server, path).await.0);
    }
    took.sort_unstable();
    (took[TIMES / 2], took[TIMES * 95 / 100 - 1])
}

#[tokio::test]
async fn the_figures_come_from_the_day_tables_and_stay_quick() {
    let server = server().await;
    server.brand_company(the_brand()).await;
    for name in [
        "Glow Desk",
        "Salon Pilot",
        "Chair Time",
        "Cut Plan",
        "Book Mirror",
    ] {
        server.competitor(name).await;
    }
    let days = DAYS.map(|days| days.parse::<i64>().expect("a number of days"));
    let last = day_of(TEST_NOW);
    let first = last - Duration::days(days.unwrap_or(1) - 1);
    let fill = FILL
        .replace("DATE 'FIRST'", &format!("DATE '{first}'"))
        .replace("DATE 'LAST'", &format!("DATE '{last}'"));
    let run = async |statements: &str| {
        let owner = server.database.owner().await.txn().await;
        let owner = owner.expect("a transaction");
        let done = owner.conn().execute_unprepared(statements).await;
        done.expect("the statements ran");
        owner.commit().await.expect("committed");
    };
    run(&fill).await;

    if days.is_some() {
        let txn = server.txn().await;
        let stored = answer::Entity::find().count(txn.conn()).await;
        println!("{} answers", stored.expect("a count"));
        let mut slow = Vec::new();
        for path in FIGURES.iter().chain(&OTHERS) {
            let (middle, most) = timed(&server, path).await;
            println!("{path} {middle:?} in the middle, {most:?} at the 95th percentile");
            if most > LIMIT && FIGURES.contains(path) {
                slow.push(*path);
            }
        }
        assert!(slow.is_empty(), "over {LIMIT:?}: {slow:?}");
    }

    for path in OTHERS {
        page(&server, path).await;
    }
    let mut before = Vec::new();
    for path in FIGURES {
        before.push(page(&server, path).await.1);
    }
    if days.is_some() {
        return;
    }
    assert!(before[0].contains("\"answered\":3000"), "{}", before[0]);
    run("DELETE FROM visibility_answers").await;
    for (path, before) in FIGURES.iter().zip(before) {
        assert_eq!(page(&server, path).await.1, before, "{path}");
    }
}
