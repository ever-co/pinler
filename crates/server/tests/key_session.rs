// SPDX-License-Identifier: Apache-2.0
//! Whoever signs out of a workspace they opened with a key in the browser ends that session everywhere: a copy of its
//! cookie opens nothing afterwards, in no browser and not after a restart. Another browser with the same key stays, until
//! the key itself is revoked.
#![expect(
    clippy::expect_used,
    clippy::panic,
    unreachable_pub,
    reason = "a test stops where it fails, and shares its helpers with other files"
)]

mod accounts;
mod common;

use std::collections::HashMap;
use std::net::SocketAddr;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_core::clock::{Clock as _, SystemClock};
use ever_pinler_core::env::Env;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::workspaces;
use ever_pinler_identity_api::testing::person;
use ever_pinler_plugin_host::{Registry, migration_set};
use ever_pinler_server::{Role, Running, product, start};
use serde_json::json;

use crate::accounts::{Accounts, Known};
use crate::common::{config, get, send};

const OPERATOR_KEY: &str = "made-up-operator-key-of-the-key-session-tests";
const PROGRAM_KEY: &str = "pnl_Vb3nQx8KmT2zLw7RcY5pHj9DfS4gAe6uNk1XqZ0MrTy";
const AUTH_SECRET: &str = "made-up-auth-secret-of-the-key-session-tests";
const SESSION_SECRET: &str = "made-up-web-session-secret-of-the-tests-0";

async fn server(database: &TestDatabase, build: &Registry, more: &[(&str, &str)]) -> Running {
    let addresses = database.addresses();
    let keys = json!({ "acme": OPERATOR_KEY }).to_string();
    let mut variables = vec![
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
        ("PINLER_API_KEYS", keys.as_str()),
        ("PINLER_AUTH_SECRET", AUTH_SECRET),
        ("PINLER_WEB_SESSION_SECRET", SESSION_SECRET),
    ];
    variables.extend(more);
    let pairs = variables.iter();
    let pairs = pairs.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    let env: Env<HashMap<String, String>> = Env::from_source(pairs.collect());
    let settings = config(&variables);
    let parts = product(&settings, &env, build).await;
    let running = start(&settings, parts.expect("a sound build")).await;
    running.expect("a server")
}

fn web(server: &Running) -> SocketAddr {
    server.address(Role::Web).expect("an address")
}

/// Keeps the workspace of the person the made-up accounts know, as their sign-up does.
async fn keep_workspace(database: &TestDatabase) {
    let txn = database.app().await.plain_txn().await;
    let txn = txn.expect("a transaction");
    let own = person(1).own_workspace;
    let added = workspaces::add(&txn, &own, SystemClock.now()).await;
    assert!(added.expect("an answer"), "the workspace of the person");
    txn.commit().await.expect("the workspace is kept");
}

/// Pastes a key in a browser, and gives back the cookie it holds from then on.
async fn paste(server: &Running, key: &str) -> String {
    let web = web(server);
    let request = Request::post("/api/session")
        .header("origin", format!("http://{web}"))
        .body(Body::from(json!({ "token": key }).to_string()));
    let opened = send(web, request.expect("a request")).await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.text);
    let mut cookies = opened.headers.get_all("set-cookie").iter();
    let cookie = cookies.find_map(|cookie| {
        let pair = cookie.to_str().ok()?.split(';').next()?;
        pair.strip_prefix("pinler_session=")?;
        Some(pair.to_owned())
    });
    cookie.expect("a key session")
}

/// Whether a page that holds this cookie reads the workspace: its list of modules, which every build has and pages call.
async fn opens(server: &Running, cookie: &str) -> bool {
    let request = Request::get("/api/v1/platform/modules").header("cookie", cookie);
    let answer = send(web(server), request.body(Body::empty()).expect("a request")).await;
    match answer.status {
        StatusCode::OK => true,
        StatusCode::UNAUTHORIZED => false,
        other => panic!("{other}: {}", answer.text),
    }
}

async fn sign_out(server: &Running, cookie: &str) {
    let web = web(server);
    let request = Request::delete("/api/session")
        .header("origin", format!("http://{web}"))
        .header("cookie", cookie);
    let ended = send(web, request.body(Body::empty()).expect("a request")).await;
    assert_eq!(ended.status, StatusCode::OK, "{}", ended.text);
}

#[tokio::test]
async fn a_kept_copy_opens_nothing_after_the_sign_out_and_a_restart() {
    let database = TestDatabase::migrated([migration_set()]).await;
    let running = server(&database, &compose(), &[]).await;
    let here = paste(&running, OPERATOR_KEY).await;
    let copy = here.clone();
    let elsewhere = paste(&running, OPERATOR_KEY).await;
    assert!(opens(&running, &copy).await);
    sign_out(&running, &here).await;
    assert!(!opens(&running, &copy).await, "a copy of the cookie works");
    assert!(opens(&running, &elsewhere).await);
    let request = Request::get("/api/boot").header("cookie", copy.as_str());
    let request = request.body(Body::empty()).expect("a request");
    let boot = send(web(&running), request).await;
    let nobody = get(web(&running), "/api/boot").await;
    assert_eq!(boot.text, nobody.text, "the page of somebody signed out");
    assert!(running.stop().await);

    let again = server(&database, &compose(), &[]).await;
    assert!(!opens(&again, &copy).await, "the restart brought it back");
    assert!(opens(&again, &elsewhere).await);
    assert!(again.stop().await);
}

/// The operator may leave out the module that keeps accounts, and still open a workspace with a key.
#[tokio::test]
async fn a_server_without_accounts_ends_a_key_session_as_well() {
    let database = TestDatabase::migrated([migration_set()]).await;
    let alone = [("PINLER_MODULES", "platform")];
    let running = server(&database, &compose(), &alone).await;
    let here = paste(&running, OPERATOR_KEY).await;
    let elsewhere = paste(&running, OPERATOR_KEY).await;
    sign_out(&running, &here).await;
    assert!(!opens(&running, &here).await);
    assert!(opens(&running, &elsewhere).await);
    assert!(running.stop().await);
}

#[tokio::test]
async fn a_revoked_key_opens_nothing_at_once_in_any_browser() {
    let database = TestDatabase::migrated([migration_set()]).await;
    keep_workspace(&database).await;
    let accounts = Accounts::new(&Known {
        auth_secret: AUTH_SECRET,
        session: "made-up-session-of-the-key-session-tests",
        key: PROGRAM_KEY,
        broken_key: "pnl_nobody-asks-for-this-one",
    });
    let build = compose()
        .without("identity")
        .without("workspaces")
        .module(accounts.identity())
        .module(accounts.workspaces());
    let modules = [("PINLER_MODULES", "platform,identity,workspaces")];
    let running = server(&database, &build, &modules).await;
    let browsers = [
        paste(&running, PROGRAM_KEY).await,
        paste(&running, PROGRAM_KEY).await,
    ];
    for cookie in &browsers {
        assert!(opens(&running, cookie).await);
    }
    accounts.revoke(PROGRAM_KEY);
    for cookie in &browsers {
        assert!(!opens(&running, cookie).await);
    }
    assert!(running.stop().await);
}
