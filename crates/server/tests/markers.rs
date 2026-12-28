// SPDX-License-Identifier: Apache-2.0
//! Invented credentials of every kind go through a server that logs everything it can, and none of them, nor any 16
//! letters of one, comes out again: not in the log, not in the measurements, not in any row of the database. A session
//! and an integration key work, the demo hands out its keys, and the store of keys fails for one key.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    dead_code,
    reason = "a test stops where it fails, and the example module does more than this test asks for"
)]

mod accounts;
mod common;
#[path = "../../module-api/tests/example_module/store.rs"]
mod store;
#[path = "../../module-api/tests/example_module/words.rs"]
mod words;

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use axum::body::Body;
use axum::http::Request;
use ever_pinler_api::compose;
use ever_pinler_auth::settings::DemoSettings;
use ever_pinler_core::env::Env;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_plugin_host::migration_set;
use ever_pinler_server::{Role, Running, product, start};
use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

use crate::accounts::{Accounts, Known};
use crate::common::{config, get, private, send};
use crate::words::WordsModule;

/// The key of the operator, which works.
const OPERATOR: &str = "Qv7tLm2xRz9KwP4nBc8YhJd3Fs6GaE1u";
/// The secrets of the settings.
const AUTH_SECRET: &str = "Wn5rTy8kXp2MzQ7vLb4HcJ9dGs3FeA6uNq1R";
const SESSION_SECRET: &str = "Hx3mVb7QpL9tZr2KwN6yCd4JfS8gAe5uTk1P";
/// Credentials nobody gave out.
const WRONG_KEY: &str = "Zk4pRw9LmT2xQv7NcB5yHd8JsF3gEa6uYt1M";
const BROWSER_SESSION: &str = "Pm8vXq3LrK7tZw2NbY9cHj4DfS6gAe1uRn5Q";
const SEALED_SESSION: &str = "Ty6kQm1xLp9RvZ3wNb7CjH2dFs8gAe4uKq5X";
const SIGNED_TOKEN: &str = "eyJMarkerHeader.Rq2vLx8KmT5zPw9NcY3bHj7.dFs4gAe6uMarkerSig";
/// Credentials the server knows: an integration key, an open session, and a key whose store fails.
const INTEGRATION_KEY: &str = "pnl_Vb3nQx8KmT2zLw7RcY5pHj9DfS4gAe6uNk1XqZ0MrTy";
const SESSION: &str = "Rs4tNp9QmX2vKw7LcB3yHd8JfG5uAe1zTq6M";
const BROKEN_KEY: &str = "pnl_Bk8wRt3NmQ6zXv1LcP9yHd4JfS7gAe2uTn5MqZ0WrKx";
/// The value of a public link, and the secret the keys of the demo come from.
const LINK_VALUE: &str = "Lk7mQp2XvR9tZw4NcB8yHj3DfS6gAe1uPn5W";
const DEMO_SECRET: &str = "Dm9xQv4LpR7tKw2NzB6cHj8YfS3gAe5uTn1R";

/// The key of the first role of the demo, as the server derives it.
fn demo_key() -> String {
    let demo = DemoSettings {
        secret: Secret::new(DEMO_SECRET),
        reset_hours: 24,
        sign_up_url: "https://app.example.com/account/sign-in?mode=signup".to_owned(),
    };
    let mut keys = demo.role_keys();
    keys.next().expect("a role").1.reveal().to_owned()
}

fn markers() -> Vec<String> {
    let made = [
        OPERATOR,
        AUTH_SECRET,
        SESSION_SECRET,
        WRONG_KEY,
        BROWSER_SESSION,
        SEALED_SESSION,
        SIGNED_TOKEN,
        INTEGRATION_KEY,
        SESSION,
        BROKEN_KEY,
        LINK_VALUE,
        DEMO_SECRET,
    ];
    let mut markers: Vec<String> = made.map(str::to_owned).into();
    markers.push(demo_key());
    markers
}

/// Every line the server writes, at every level.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn text(&self) -> String {
        let lines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&lines).into_owned()
    }
}

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let mut lines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        lines.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Captured {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

/// Where a marker, or 16 letters of one, stands in a text.
fn leaks(text: &str, place: &str) -> Vec<String> {
    let mut found = Vec::new();
    for marker in markers() {
        let windows = marker.as_bytes().windows(16);
        let piece = windows
            .filter_map(|piece| std::str::from_utf8(piece).ok())
            .find(|piece| text.contains(piece));
        if let Some(piece) = piece {
            found.push(format!("{place} holds {piece}, a piece of a credential"));
        }
    }
    found
}

async fn server(database: &TestDatabase) -> Running {
    let addresses = database.addresses();
    let keys = json!({ "acme": OPERATOR }).to_string();
    let variables = [
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
        ("PINLER_MODULES", "platform,words,identity,workspaces"),
        ("PINLER_API_KEYS", keys.as_str()),
        ("PINLER_AUTH_SECRET", AUTH_SECRET),
        ("PINLER_WEB_SESSION_SECRET", SESSION_SECRET),
        ("PINLER_AUTH_URL", "http://localhost:14421"),
        ("PINLER_AUTH_SMTP_URL", "smtp://localhost:1025"),
        ("PINLER_AUTH_EMAIL_FROM", "Pinler <local@example.test>"),
        ("PINLER_DEMO", "true"),
        ("PINLER_DEMO_SECRET", DEMO_SECRET),
        ("RUST_LOG", "trace"),
    ];
    let pairs = variables.map(|(name, value)| (name.to_owned(), value.to_owned()));
    let env: Env<HashMap<String, String>> = Env::from_source(pairs.into());
    let mut settings = config(&variables);
    settings.listen.private = Some(private());
    let accounts = Accounts::new(&Known {
        auth_secret: AUTH_SECRET,
        session: SESSION,
        key: INTEGRATION_KEY,
        broken_key: BROKEN_KEY,
    });
    let build = compose()
        .without("identity")
        .without("workspaces")
        .module(WordsModule)
        .module(accounts.identity())
        .module(accounts.workspaces());
    let parts = product(&settings, &env, &build)
        .await
        .expect("a sound build");
    start(&settings, parts).await.expect("a server")
}

/// One request with these headers, to an address of the server.
async fn send_with(
    server: &Running,
    role: Role,
    call: (&str, &str, &str),
    headers: &[(&str, String)],
) {
    let (method, path, body) = call;
    let mut request = Request::builder().method(method).uri(path);
    request = request.header("content-type", "application/json");
    request = request.header("accept", "application/json, text/event-stream");
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    let at = server.address(role).expect("an address");
    let _ = send(
        at,
        request
            .body(Body::from(body.to_owned()))
            .expect("a request"),
    )
    .await;
}

/// Every kind of credential, on every surface: right and wrong keys, a session, cookies of a browser, a signed token, a
/// link, a key of the demo.
async fn every_kind_of_credential(server: &Running) {
    let bearer = |key: &str| ("authorization", format!("Bearer {key}"));
    let cookies =
        format!("pinler-id.session_token={BROWSER_SESSION}; pinler_session={SEALED_SESSION}");
    let signed_in = format!("pinler-id.session_token={SESSION}; pinler_workspace=acme");
    let origin = ("origin", "http://127.0.0.1".to_owned());
    let browsers = [
        [("cookie", cookies), origin.clone()],
        [("cookie", signed_in), origin],
    ];
    let add = ("POST", "/v1/words", r#"{"text":"marked"}"#);
    let list = ("GET", "/v1/words", "");
    let tool = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "add_word", "arguments": { "text": "by an agent" } } })
    .to_string();
    let agent = ("POST", "/mcp", tool.as_str());
    let demo = demo_key();
    let keys = [
        OPERATOR,
        WRONG_KEY,
        SIGNED_TOKEN,
        INTEGRATION_KEY,
        BROKEN_KEY,
        LINK_VALUE,
        &demo,
    ];
    for key in keys {
        send_with(server, Role::Api, add, &[bearer(key)]).await;
        send_with(
            server,
            Role::Api,
            list,
            &[bearer(key), ("x-api-key", key.to_owned())],
        )
        .await;
        send_with(server, Role::Mcp, agent, &[bearer(key)]).await;
    }
    let session = ("authorization", format!("PinlerSession {SESSION}"));
    send_with(server, Role::Api, add, std::slice::from_ref(&session)).await;
    send_with(
        server,
        Role::Api,
        ("GET", "/v1/platform/me", ""),
        &[session],
    )
    .await;
    for browser in &browsers {
        send_with(server, Role::Api, list, browser).await;
        send_with(server, Role::Web, ("GET", "/", ""), browser).await;
        send_with(server, Role::Api, ("GET", "/v1/platform/me", ""), browser).await;
    }
}

/// Who `/v1/platform/me` says calls with this header, or the status of the refusal.
async fn caller_with(server: &Running, header: (&str, String)) -> String {
    let request = Request::get("/v1/platform/me").header(header.0, header.1.as_str());
    let at = server.address(Role::Api).expect("an address");
    let answer = send(at, request.body(Body::empty()).expect("a request")).await;
    let me: serde_json::Value = serde_json::from_str(&answer.text).unwrap_or_default();
    me["caller"]
        .as_str()
        .map_or_else(|| answer.status.to_string(), str::to_owned)
}

/// Every row of every table, as text.
async fn every_row(database: &TestDatabase) -> String {
    let admin = Database::connect(database.addresses().admin.as_str())
        .await
        .expect("a connection");
    let tables = "SELECT table_schema || '.' || table_name AS name FROM information_schema.tables \
        WHERE table_type = 'BASE TABLE' AND table_schema NOT IN ('pg_catalog', 'information_schema')";
    let tables = admin
        .query_all_raw(Statement::from_string(DbBackend::Postgres, tables))
        .await;
    let mut text = String::new();
    for table in tables.expect("the tables") {
        let name: String = table.try_get("", "name").expect("a name");
        let rows = format!("SELECT row_to_json(t)::text AS row FROM {name} t");
        let rows = admin
            .query_all_raw(Statement::from_string(DbBackend::Postgres, rows))
            .await;
        for row in rows.expect("the rows") {
            let row: String = row.try_get("", "row").expect("a row");
            text.push_str(&row);
            text.push('\n');
        }
    }
    text
}

#[tokio::test]
async fn no_credential_comes_out_of_the_server_in_any_form() {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(captured.clone());
    tracing::subscriber::set_global_default(subscriber.finish())
        .expect("the only log of this test");
    let database = TestDatabase::migrated([migration_set()]).await;
    let server = server(&database).await;
    every_kind_of_credential(&server).await;
    let bearer = |key: &str| ("authorization", format!("Bearer {key}"));
    let session = ("authorization", format!("PinlerSession {SESSION}"));
    let callers = [
        caller_with(&server, bearer(INTEGRATION_KEY)).await,
        caller_with(&server, session).await,
        caller_with(&server, bearer(&demo_key())).await,
    ];
    assert_eq!(
        callers,
        ["integration_key", "account", "demo_role"],
        "a credential that should work"
    );
    let measured = get(
        server.private_address().expect("the private address"),
        "/metrics",
    )
    .await;
    let rows = every_row(&database).await;
    assert!(
        rows.contains("marked") && rows.contains("by an agent"),
        "the calls did not arrive"
    );
    assert!(server.stop().await);

    let log = captured.text();
    assert!(log.contains("answered"), "the log was not captured");
    let failed = "a credential could not be looked up";
    assert!(log.contains(failed), "the store of keys never failed");
    let mut found = leaks(&log, "the log");
    found.extend(leaks(&measured.text, "the measurements"));
    found.extend(leaks(&rows, "the database"));
    assert!(found.is_empty(), "{}", found.join("\n"));

    tracing::info!(authorization = %format!("Bearer {WRONG_KEY}"), "a planted log of a header");
    assert_eq!(
        leaks(&captured.text(), "the log").len(),
        1,
        "a planted log is not found"
    );
}
