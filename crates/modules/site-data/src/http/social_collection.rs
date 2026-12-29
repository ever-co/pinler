// SPDX-License-Identifier: Apache-2.0
//! A paid page is simulated at the contract boundary. Everything else uses the same
//! requests, jobs and PostgreSQL transactions as the application.
use axum::http::{Method, StatusCode};
use ever_pinler_core::{
    async_trait,
    contract::{Answer, Call, CallError},
    principal::Caller,
};
use ever_pinler_jobs::JobHandler;
use ever_pinler_site_source_api::fake::FakeSource;
use ever_pinler_social_source_api::{
    Kind, PROFILE_UNAVAILABLE, Post, Profile, ReadAsk, Reading, Reply, SocialSource,
};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use time::Duration;

use super::tests::{Server, server_offering};
use crate::{
    SiteDataModule,
    social::jobs::{Collect, Plan},
};

struct Steps(Mutex<VecDeque<(Kind, Answer<Reading>)>>);

#[async_trait]
impl SocialSource for Steps {
    async fn read(&self, _: &Call, ask: ReadAsk) -> Answer<Reading> {
        let (kind, answer) = self
            .0
            .lock()
            .expect("lock")
            .pop_front()
            .expect("no extra paid page");
        assert_eq!(ask.kind, kind);
        assert_eq!(ask.handle, "example");
        answer
    }
}

fn snapshot(followers: i64) -> (Kind, Answer<Reading>) {
    (
        Kind::Profile,
        Ok(Reading {
            profile: Some(Profile {
                followers: Some(followers),
                ..Profile::default()
            }),
            ..Reading::default()
        }),
    )
}

fn posts(likes: i64) -> (Kind, Answer<Reading>) {
    (
        Kind::Posts,
        Ok(Reading {
            posts: vec![Post {
                id: "p1".into(),
                url: "https://example.test/1".into(),
                text: "A new article".into(),
                published: TEST_NOW - Duration::HOUR,
                likes: Some(likes),
                views: Some(100),
                ..Post::default()
            }],
            ..Reading::default()
        }),
    )
}

fn replies() -> (Kind, Answer<Reading>) {
    let reply = |id: &str, thread: &str| Reply {
        id: id.into(),
        thread: thread.into(),
        published: TEST_NOW,
    };
    (
        Kind::Replies,
        Ok(Reading {
            replies: vec![reply("r1", "p1"), reply("r2", "external")],
            ..Reading::default()
        }),
    )
}

async fn tracked(steps: Vec<(Kind, Answer<Reading>)>) -> (Server, String) {
    let source = Arc::new(Steps(Mutex::new(steps.into())));
    let mut server = server_offering(FakeSource::sample().expect("fixture"), None, |host| {
        host.offer::<dyn SocialSource>(source)
    })
    .await;
    server.owner.caller = Caller::LocalOwner;
    let (status, result) = server
        .send(
            Method::POST,
            "/social/budget",
            Some(json!({"dailyCents":1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    let (status, account) = server
        .send(
            Method::POST,
            "/social",
            Some(json!({"network":"x","handle":"Example"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{account}");
    let refresh = format!(
        "/social/{}/refresh",
        account["id"].as_str().expect("account id")
    );
    (server, refresh)
}

async fn run(server: &Server, kind: &str) {
    let cx = server.host.context(&SiteDataModule);
    let job = server
        .host
        .jobs()
        .into_iter()
        .rfind(|j| j.kind.as_str() == kind)
        .expect("queued");
    if kind == "social-page" {
        Collect.run(&cx, &job).await.expect("read");
    } else {
        Plan.run(&cx, &job).await.expect("plan");
    }
}

async fn report(server: &Server) -> Value {
    let (status, body) = server
        .send(Method::GET, "/social?days=7&sort=views&limit=1", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

#[tokio::test]
async fn daily_readings_measure_growth_and_refresh_the_same_post_without_counting_own_threads() {
    let (server, path) = tracked(vec![
        snapshot(100),
        posts(2),
        replies(),
        snapshot(110),
        posts(11),
        replies(),
    ])
    .await;
    run(&server, "social-daily").await;
    for _ in 0..3 {
        run(&server, "social-page").await;
    }
    let first = report(&server).await;
    let metrics = &first["accounts"][0]["metrics"];
    assert_eq!(metrics["growth"], Value::Null);
    assert_eq!(metrics["replies"], 1);
    assert_eq!(metrics["engagement"], 2.0);
    assert_eq!(metrics["comments"], Value::Null);
    assert_eq!(first["posts"][0]["id"], "p1");
    assert_eq!(first["reservedMicros"], 1660);
    assert_eq!(first["halted"], false);
    assert_eq!(first["activity"].as_array().expect("calendar").len(), 7);
    let (status, due) = server.send(Method::POST, "/social/refresh-due", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(due["queued"], 0);
    assert_eq!(
        server.send(Method::POST, &path, None).await.0,
        StatusCode::CONFLICT
    );
    server.host.clock().advance(Duration::DAY);
    run(&server, "social-daily").await;
    for _ in 0..3 {
        run(&server, "social-page").await;
    }
    let second = report(&server).await;
    assert_eq!(second["history"].as_array().expect("days").len(), 2);
    let numbers = &second["brands"][0]["metrics"];
    assert_eq!(numbers["growth"], 10);
    assert_eq!(numbers["posts"], 1);
    assert_eq!(numbers["engagement"], 10.0);
    assert_eq!(numbers["viewsPerPost"], 100.0);
    assert_eq!(second["posts"][0]["likes"], 11);
    assert_eq!(second["platforms"][0]["metrics"]["followers"], 110);
    server.host.clock().advance(Duration::HOUR);
    assert_eq!(
        server.send(Method::POST, &path, None).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn private_profiles_pause_and_queued_work_cannot_spend_after_removal() {
    let refused = CallError::permanent(PROFILE_UNAVAILABLE, "private");
    let (server, path) = tracked(vec![(Kind::Profile, Err(refused))]).await;
    run(&server, "social-daily").await;
    run(&server, "social-page").await;
    assert_eq!(report(&server).await["accounts"][0]["paused"], true);
    server.host.clock().advance(Duration::DAY);
    assert_eq!(
        server.send(Method::POST, &path, None).await.0,
        StatusCode::CONFLICT
    );
    let id = path.trim_end_matches("/refresh");
    server
        .send(
            Method::POST,
            id,
            Some(json!({"network":"x","handle":"example"})),
        )
        .await;
    run(&server, "social-daily").await;
    let queued = server
        .host
        .jobs()
        .into_iter()
        .rfind(|j| j.kind.as_str() == "social-page")
        .expect("pending");
    server
        .send(Method::POST, &format!("{id}/remove"), None)
        .await;
    Collect
        .run(&server.host.context(&SiteDataModule), &queued)
        .await
        .expect("no call");
    assert_eq!(report(&server).await["accounts"], json!([]));
}

#[tokio::test]
async fn three_failed_reads_stop_this_workspace_until_the_next_utc_day() {
    let failed = || {
        (
            Kind::Profile,
            Err(CallError::retry("busy", "upstream busy")),
        )
    };
    let (server, path) = tracked(vec![failed(), failed(), failed(), snapshot(50)]).await;
    run(&server, "social-daily").await;
    for _ in 0..3 {
        run(&server, "social-page").await;
    }
    let blocked = report(&server).await;
    assert_eq!(blocked["halted"], true);
    assert!(blocked["accounts"][0]["error"].is_string());
    assert_eq!(blocked["history"], json!([]));
    server.host.clock().advance(Duration::HOUR);
    assert_eq!(
        server.send(Method::POST, &path, None).await.0,
        StatusCode::OK
    );
    run(&server, "social-refresh").await;
    run(&server, "social-page").await;
    assert_eq!(report(&server).await["history"], json!([]));
    server.host.clock().advance(Duration::DAY);
    run(&server, "social-daily").await;
    run(&server, "social-page").await;
    assert_eq!(
        report(&server).await["accounts"][0]["metrics"]["followers"],
        50
    );
}

#[tokio::test]
async fn a_zero_limit_prevents_the_next_queued_page_and_keeps_the_last_reading() {
    let (server, _) = tracked(vec![snapshot(500)]).await;
    run(&server, "social-daily").await;
    run(&server, "social-page").await;
    let (status, _) = server
        .send(
            Method::POST,
            "/social/budget",
            Some(json!({"dailyCents":0})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    run(&server, "social-page").await;
    let paused = report(&server).await;
    assert_eq!(paused["accounts"][0]["metrics"]["followers"], 500);
    assert_eq!(paused["activity"], json!([]));
    assert!(paused["accounts"][0]["error"].is_string());
}
