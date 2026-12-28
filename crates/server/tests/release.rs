// SPDX-License-Identifier: Apache-2.0
//! What a release does not have.
#![cfg(not(feature = "test-controls"))]
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ever_pinler_server::{Role, ServerParts, start};

use crate::common::{config, private, send};

#[tokio::test]
async fn nobody_sets_the_time_of_a_release() {
    let mut config = config(&[("PINLER_TEST_CONTROLS_SECRET", "made-up-secret")]);
    config.listen.private = Some(private());
    let server = start(&config, ServerParts::default()).await;
    let server = server.expect("a server");
    let at = server.private_address().expect("a private address");
    for path in ["/set-clock", "/advance", "/run-due"] {
        let request = Request::post(path).header("authorization", "Bearer made-up-secret");
        let request = request.body(Body::empty()).expect("a request");
        let answer = send(at, request).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
    }
    server.stop().await;
}

#[tokio::test]
async fn a_release_has_no_probe_of_the_guard() {
    let config = config(&[("PINLER_TEST_CONTROLS_SECRET", "made-up-secret")]);
    let server = start(&config, ServerParts::default())
        .await
        .expect("a server");
    let api = server.address(Role::Api).expect("an address");
    let names = [
        "plain",
        "read",
        "research",
        "account",
        "viewers",
        "owners",
        "owners-viewers",
    ];
    let more = [
        "owners-account",
        "read-owners",
        "read-account",
        "demo",
        "demo-account",
    ];
    let free = ["free-read", "free-viewers", "free-plain"];
    for name in names.into_iter().chain(more).chain(free) {
        for method in ["GET", "POST"] {
            let path = format!("/v1/test/probe/{name}");
            let request = Request::builder().method(method).uri(&path);
            let request = request.header("authorization", "Bearer made-up-secret");
            let answer = send(api, request.body(Body::empty()).expect("a request")).await;
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method} {path}");
        }
    }
    server.stop().await;
}
