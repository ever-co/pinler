// SPDX-License-Identifier: Apache-2.0
//! A server of an operator lets in whom its settings name, and nobody else: the keys of the operator and of the demo,
//! each in its workspace, made sure of at start.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    dead_code,
    reason = "a test stops where it fails, and the example module does more than this test asks for"
)]

mod common;
#[path = "../../module-api/tests/example_module/store.rs"]
mod store;
#[path = "../../module-api/tests/example_module/words.rs"]
mod words;

use std::collections::HashMap;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ever_pinler_core::env::Env;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::{Module as _, ModuleContext, WorkspaceOrder};
use ever_pinler_plugin_host::{Registry, migration_set};
use ever_pinler_server::{Role, Running, ServerParts, StartError, product, start};
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use crate::common::{OPERATOR_KEYS, config, get, private, send};
use crate::words::WordsModule;

const ACME: &str = "acme-made-up-operator-key-of-the-sign-in-tests";
const BIRCH: &str = "birch-made-up-operator-key-of-the-sign-in-test";
const DEMO_SECRET: &str = "made-up-demo-secret-of-the-golden-files-0";

fn keys(pairs: &[(&str, &str)]) -> String {
    let pairs = pairs.iter().map(|(name, key)| (*name, *key));
    json!(pairs.collect::<HashMap<&str, &str>>()).to_string()
}

async fn database() -> TestDatabase {
    let words = WordsModule.migrations().expect("the tables of the module");
    TestDatabase::migrated([migration_set(), words]).await
}

/// What `product` makes of these settings, beside the database.
async fn made_of(
    database: &TestDatabase,
    more: &[(&str, &str)],
) -> Result<ServerParts, StartError> {
    let addresses = database.addresses();
    let mut variables = vec![
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
    ];
    variables.extend(more);
    let pairs = variables.iter();
    let pairs = pairs.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    let env: Env<HashMap<String, String>> = Env::from_source(pairs.collect());
    let registry = Registry::default().module(WordsModule);
    product(&config(&variables), &env, &registry).await
}

async fn running(database: &TestDatabase, more: &[(&str, &str)]) -> Running {
    let parts = made_of(database, more).await.expect("a sound build");
    start(&config(&[]), parts).await.expect("a server")
}

async fn words(server: &Running, authorization: Option<&str>) -> (StatusCode, Value) {
    let api = server.address(Role::Api).expect("an address");
    let mut request = Request::get("/v1/words");
    if let Some(sent) = authorization {
        request = request.header("authorization", sent);
    }
    let answer = send(api, request.body(Body::empty()).expect("a request")).await;
    let body = serde_json::from_str(&answer.text).expect("an answer in JSON");
    (answer.status, body)
}

#[tokio::test]
async fn a_key_of_the_operator_opens_its_own_workspace_and_no_other() {
    let database = database().await;
    let keys = keys(&[("acme", ACME), ("birch", BIRCH)]);
    let server = running(&database, &[("PINLER_API_KEYS", &keys)]).await;
    let api = server.address(Role::Api).expect("an address");
    let request = Request::post("/v1/words")
        .header("authorization", format!("Bearer {ACME}"))
        .header("content-type", "application/json")
        .body(Body::from(r#"{"text":"pinboard"}"#));
    let added = send(api, request.expect("a request")).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);

    let (status, of_acme) = words(&server, Some(&format!("bearer {ACME}"))).await;
    assert_eq!(
        (status, of_acme.as_array().map(Vec::len)),
        (StatusCode::OK, Some(1))
    );
    let (status, of_birch) = words(&server, Some(&format!("Bearer {BIRCH}"))).await;
    assert_eq!((status, of_birch), (StatusCode::OK, json!([])));
    let nobody = "A valid project tenant credential is required.";
    for sent in [
        None,
        Some("Bearer made-up-key-that-nobody-ever-set-here"),
        Some(ACME),
    ] {
        let (status, problem) = words(&server, sent).await;
        assert_eq!(
            (status, &problem["message"]),
            (StatusCode::UNAUTHORIZED, &json!(nobody))
        );
    }
    assert!(server.stop().await);
}

#[tokio::test]
async fn the_workspaces_of_the_settings_are_made_once_however_many_servers_start() {
    let database = database().await;
    let keys = keys(&[("cedar", ACME), ("dune", BIRCH)]);
    let set = [
        ("PINLER_API_KEYS", keys.as_str()),
        ("PINLER_DEMO", "true"),
        ("PINLER_DEMO_SECRET", DEMO_SECRET),
    ];
    let (first, second) = tokio::join!(made_of(&database, &set), made_of(&database, &set));
    let named = [
        "cedar",
        "dune",
        "demo-founder",
        "demo-marketing-lead",
        "demo-agency-strategist",
    ];
    let found = async |parts: &ServerParts| {
        let cx = &parts.modules[0].context;
        let mut found: Vec<Workspace> = Vec::new();
        for name in named {
            let one = cx
                .workspaces()
                .named(&WorkspaceName::from_static(name))
                .await;
            found.push(one.expect("the list").expect("made at start"));
        }
        found
    };
    let first = found(&first.expect("a sound build")).await;
    assert_eq!(first, found(&second.expect("a sound build")).await);
    let restarted = made_of(&database, &set).await.expect("a sound build");
    assert_eq!(first, found(&restarted).await);
    let without = made_of(&database, &[("PINLER_API_KEYS", &keys)]).await;
    let kept = found(&without.expect("a sound build")).await;
    assert_eq!(
        first, kept,
        "a name that left the settings keeps its workspace"
    );
}

#[tokio::test]
async fn a_role_of_the_demo_works_in_its_workspace_and_the_sign_in_page_names_the_roles() {
    let database = database().await;
    let set = [("PINLER_DEMO", "true"), ("PINLER_DEMO_SECRET", DEMO_SECRET)];
    let server = running(&database, &set).await;
    // The key of the role "founder", as the old server derived it from this secret.
    let founder = "Bearer QJRza3SMDslu0nj9r3tgq9lvGpSCnaVUmmK7aHLp00A";
    let (status, _) = words(&server, Some(founder)).await;
    assert_eq!(status, StatusCode::OK);
    let web = server.address(Role::Web).expect("an address");
    let boot = common::get(web, "/api/boot").await;
    let boot: Value = serde_json::from_str(&boot.text).expect("a document");
    let roles = boot["signIn"]["demoRoles"].as_array().expect("the roles");
    let roles: Vec<&Value> = roles.iter().map(|role| &role["id"]).collect();
    assert_eq!(roles, ["marketing-lead", "agency-strategist", "founder"]);
    assert!(server.stop().await);
}

/// A key pasted in the browser opens its workspace there: the web app seals it into a cookie, and the guard opens the
/// seal at the next call.
#[tokio::test]
async fn a_key_pasted_in_the_browser_opens_its_workspace_there() {
    let database = database().await;
    let keys = keys(&[("acme", ACME)]);
    let server = running(&database, &[("PINLER_API_KEYS", &keys)]).await;
    let web = server.address(Role::Web).expect("an address");
    let origin = format!("http://{web}");
    let paste = |key: &str| {
        let request = Request::post("/api/session").header("origin", origin.as_str());
        let body = Body::from(json!({ "token": key }).to_string());
        request.body(body).expect("a request")
    };
    let refused = send(web, paste(BIRCH)).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "{}", refused.text);

    let opened = send(web, paste(ACME)).await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.text);
    let cookies = opened.headers.get_all("set-cookie").iter();
    let cookies: Vec<&str> = cookies.map(|one| one.to_str().expect("a text")).collect();
    let session = cookies
        .iter()
        .find_map(|one| one.strip_prefix("pinler_session="));
    let sealed = session
        .and_then(|one| one.split(';').next())
        .expect("a key session");
    let words = |cookie: Option<String>| {
        let mut request = Request::get("/api/v1/words");
        if let Some(cookie) = cookie {
            request = request.header("cookie", cookie);
        }
        request.body(Body::empty()).expect("a request")
    };
    let with_it = send(web, words(Some(format!("pinler_session={sealed}")))).await;
    assert_eq!(with_it.status, StatusCode::OK, "{}", with_it.text);
    let without = send(web, words(None)).await;
    assert_eq!(without.status, StatusCode::UNAUTHORIZED);
    assert!(server.stop().await);
}

/// A role of the demo opens in the browser with one click: the door seals the key of the role, which the browser never
/// reads, and the guard opens the seal at the next call.
#[tokio::test]
async fn a_role_of_the_demo_opens_in_the_browser_with_its_key_sealed() {
    let database = database().await;
    let set = [("PINLER_DEMO", "true"), ("PINLER_DEMO_SECRET", DEMO_SECRET)];
    let server = running(&database, &set).await;
    let web = server.address(Role::Web).expect("an address");
    let origin = format!("http://{web}");
    let choose = |role: &str| {
        let request = Request::post("/api/demo-session").header("origin", origin.as_str());
        let body = Body::from(json!({ "role": role }).to_string());
        request.body(body).expect("a request")
    };
    let refused = send(web, choose("Founder")).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.text);

    let opened = send(web, choose("founder")).await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.text);
    // The key of the role "founder", as the old server derived it from this secret.
    let founder = "QJRza3SMDslu0nj9r3tgq9lvGpSCnaVUmmK7aHLp00A";
    assert!(!opened.text.contains(founder));
    let cookies = opened.headers.get_all("set-cookie").iter();
    let cookies: Vec<&str> = cookies.map(|one| one.to_str().expect("a text")).collect();
    assert!(
        cookies.iter().all(|one| !one.contains(founder)),
        "{cookies:?}"
    );
    let session = cookies
        .iter()
        .find_map(|one| one.strip_prefix("pinler_session="));
    let sealed = session
        .and_then(|one| one.split(';').next())
        .expect("a key session");
    let request =
        Request::get("/api/v1/words").header("cookie", format!("pinler_session={sealed}"));
    let with_it = send(web, request.body(Body::empty()).expect("a request")).await;
    assert_eq!(with_it.status, StatusCode::OK, "{}", with_it.text);

    let request = Request::get("/api/boot").header("cookie", format!("pinler_session={sealed}"));
    let boot = send(web, request.body(Body::empty()).expect("a request")).await;
    let boot: Value = serde_json::from_str(&boot.text).expect("a document");
    let told = json!({
        "role": "Founder",
        "resetHours": 24,
        "signUpUrl": "https://app.pinler.com/account/sign-in?mode=signup",
    });
    assert_eq!(boot["demo"], told);
    assert!(server.stop().await);
}

#[tokio::test]
async fn a_server_that_nobody_could_sign_in_to_does_not_start() {
    let database = database().await;
    let refused = made_of(&database, &[]).await.expect_err("a refusal");
    let sentence = "Configure PINLER_API_KEYS with tenant names and distinct bearer credentials.";
    assert_eq!(refused.to_string(), format!("PINLER_API_KEYS: {sentence}"));
    let [acme, _] = two_workspaces();
    let twice = keys(&[(acme.name.as_str(), ACME), ("birch", ACME)]);
    let refused = made_of(&database, &[("PINLER_API_KEYS", &twice)]).await;
    let refused = refused.expect_err("a refusal").to_string();
    assert!(refused.starts_with("PINLER_API_KEYS: "), "{refused}");
    assert!(!refused.contains(ACME), "{refused}");
}

/// What `/ready` says of each check.
async fn checks(server: &Running) -> (StatusCode, Value) {
    let address = server.private_address().expect("a private address");
    let ready = get(address, "/ready").await;
    let answer: Value = serde_json::from_str(&ready.text).expect("an answer in JSON");
    (ready.status, answer["checks"].clone())
}

async fn fill(cx: &ModuleContext, names: &[&'static str]) {
    let txn = cx.db().plain_txn().await.expect("a transaction");
    for name in names {
        let demo = cx
            .workspaces()
            .named(&WorkspaceName::from_static(name))
            .await;
        let demo = demo.expect("the list").expect("made at start");
        let fill = cx
            .workspaces()
            .order(&txn, WorkspaceOrder::FillDemo(demo.id));
        fill.await.expect("an order");
    }
    txn.commit().await.expect("kept");
}

/// T848: the server of a demo gets no requests before each workspace of the demo was filled once. Started again over a
/// filled demo, it is ready at once.
#[tokio::test]
async fn a_server_of_the_demo_is_ready_once_each_workspace_of_the_demo_was_filled() {
    let database = database().await;
    let set = [
        OPERATOR_KEYS,
        ("PINLER_DEMO", "true"),
        ("PINLER_DEMO_SECRET", DEMO_SECRET),
    ];
    let mut answers_only = config(&[("PINLER_ROLES", "api")]);
    answers_only.listen.private = Some(private());
    let parts = made_of(&database, &set).await.expect("a sound build");
    let cx = parts.modules[0].context.clone();
    let life = parts.life.clone().expect("a database");
    let server = start(&answers_only, parts).await.expect("a server");
    let not_yet = json!({"database": "ok", "demo": "the demo workspaces are not filled yet"});
    assert_eq!(
        checks(&server).await,
        (StatusCode::SERVICE_UNAVAILABLE, not_yet.clone())
    );

    fill(&cx, &["demo-marketing-lead", "demo-founder"]).await;
    life.finish_orders().await.expect("a turn");
    let one_is_empty = (StatusCode::SERVICE_UNAVAILABLE, not_yet);
    assert_eq!(checks(&server).await, one_is_empty);
    fill(&cx, &["demo-agency-strategist"]).await;
    life.finish_orders().await.expect("a turn");
    let ready = json!({"database": "ok", "demo": "ok"});
    assert_eq!(checks(&server).await, (StatusCode::OK, ready.clone()));
    assert!(server.stop().await);

    let parts = made_of(&database, &set).await.expect("a sound build");
    let again = start(&answers_only, parts).await.expect("a server");
    assert_eq!(checks(&again).await, (StatusCode::OK, ready));
    assert!(again.stop().await);
    let parts = made_of(&database, &[OPERATOR_KEYS]).await;
    let parts = parts.expect("a sound build");
    let without = start(&answers_only, parts).await.expect("a server");
    let database_only = json!({"database": "ok"});
    assert_eq!(checks(&without).await, (StatusCode::OK, database_only));
    assert!(without.stop().await);
}
