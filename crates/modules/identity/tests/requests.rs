// SPDX-License-Identifier: Apache-2.0
//! What a page of the web app gets from the operations of this module, through the guard of the server.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ever_pinler_auth::Grants;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_mod_identity::IdentityModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;

/// A page reads the ways to sign in before anybody is signed in, and the guard lets it through to the handler: it is
/// never "Unknown operation.". Every operation of this module is open to a page (`tests/operations.rs`).
#[tokio::test]
async fn a_page_of_the_app_reaches_the_ways_to_sign_in() {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let asked = Request::get("/v1/auth/methods").body(Body::empty());
    let asked = asked.expect("a request");
    let answer = host.send_from_page(&IdentityModule, Grants::default(), None, asked);
    assert_eq!(answer.await.status(), StatusCode::OK);
}

/// An outside account sends the person back with names only it chooses (`code`, `state`, here also `iss`). The operation
/// declares no query, so the guard leaves the whole query on the request of a page, and the handler reads it as it was
/// sent. A provider this server does not know has no address here.
#[tokio::test]
async fn a_person_sent_back_by_an_outside_account_brings_its_whole_query() {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let sent = "code=a-code&state=a%20state&iss=https%3A%2F%2Fid.example.com";
    let asked = Request::get(format!("/api/auth/callback/example?{sent}")).body(Body::empty());
    let asked = asked.expect("a request");
    let answer = host.send_from_page(&IdentityModule, Grants::default(), None, asked);
    assert_eq!(answer.await.status(), StatusCode::NOT_FOUND);
    let reached = host.reached().expect("the operation got the request");
    assert_eq!(reached.path(), "/api/auth/callback/example");
    assert_eq!(reached.query(), Some(sent));
}
