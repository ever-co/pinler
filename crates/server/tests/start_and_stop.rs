// SPDX-License-Identifier: Apache-2.0
//! Servers that start, answer over the network and stop.
#![expect(
    clippy::expect_used,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::http::StatusCode;
use ever_pinler_core::async_trait;
use ever_pinler_server::{Readiness, Role, ServerParts, StartError, check_health, run, start};
use ever_pinler_worker::{Background, CancellationToken};

use crate::common::{config, get, private};

/// The database of a test: away until it is there.
#[derive(Default)]
struct Database(AtomicBool);

#[async_trait]
impl Readiness for Database {
    fn name(&self) -> &'static str {
        "database"
    }

    async fn check(&self) -> Result<(), String> {
        let there = self.0.load(Ordering::SeqCst);
        there
            .then_some(())
            .ok_or_else(|| "no connection".to_owned())
    }
}

/// Says whether it was asked to finish.
#[derive(Default)]
struct Chores(AtomicBool);

#[async_trait]
impl Background for Chores {
    fn name(&self) -> &'static str {
        "chores"
    }

    async fn run(&self, stop: CancellationToken) -> Result<(), String> {
        stop.cancelled().await;
        self.0.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[tokio::test]
async fn two_servers_run_in_one_process_and_stop_one_by_one() {
    let first = start(&config(&[]), ServerParts::default()).await;
    let second = start(&config(&[]), ServerParts::default()).await;
    let (first, second) = (first.expect("a server"), second.expect("a server"));
    let at = [&first, &second].map(|server| server.address(Role::Api).expect("an address"));
    for address in at {
        let answer = get(address, "/health").await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.text, "{\"status\":\"ok\"}");
    }
    assert!(first.stop().await);
    assert!(tokio::net::TcpStream::connect(at[0]).await.is_err());
    assert_eq!(get(at[1], "/health").await.status, StatusCode::OK);
    assert!(second.stop().await);
}

#[tokio::test]
async fn what_is_private_answers_at_the_private_address_alone() {
    let mut config = config(&[]);
    config.listen.private = Some(private());
    let database = Arc::new(Database::default());
    let parts = ServerParts {
        readiness: vec![database.clone()],
        ..ServerParts::default()
    };
    let server = start(&config, parts).await.expect("a server");
    let public = server.address(Role::Web).expect("an address");
    let operator = server.private_address().expect("an address");

    let ready = get(operator, "/ready").await;
    assert_eq!(ready.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(ready.text.contains("no connection"), "{}", ready.text);
    assert_eq!(get(public, "/health").await.status, StatusCode::OK);
    database.0.store(true, Ordering::SeqCst);
    let ready = get(operator, "/ready").await;
    assert_eq!(ready.status, StatusCode::OK);
    assert_eq!(
        ready.text,
        "{\"status\":\"ready\",\"checks\":{\"database\":\"ok\"}}"
    );
    let version = get(operator, "/version").await;
    assert!(version.text.contains(ever_pinler_core::PLATFORM_VERSION));

    let measured = get(operator, "/metrics").await.text;
    assert!(
        measured.contains("pinler_http_request_seconds_count"),
        "{measured}"
    );
    for path in ["/ready", "/version", "/metrics"] {
        assert_eq!(
            get(public, path).await.status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    server.stop().await;
}

#[tokio::test]
async fn whoever_asks_after_a_server_hears_what_does_not_answer() {
    let mut config = config(&[("PINLER_ROLES", "api,web")]);
    config.listen.private = Some(private());
    let database = Arc::new(Database::default());
    let parts = ServerParts {
        readiness: vec![database.clone()],
        ..ServerParts::default()
    };
    let server = start(&config, parts).await.expect("a server");
    let port = |role| server.address(role).expect("an address").port();
    config.listen.api.port = port(Role::Api);
    config.listen.web.port = port(Role::Web);
    // The address of every network is none to go to.
    config.listen.web.host = "0.0.0.0".to_owned();
    let private = server.private_address().expect("an address").port();
    config.listen.private.as_mut().expect("an address").port = private;

    let unwell = check_health(&config).await.expect_err("no database");
    let expected = format!("127.0.0.1:{private}/ready: it answers 503 Service Unavailable");
    assert_eq!(unwell, expected);
    database.0.store(true, Ordering::SeqCst);
    assert_eq!(check_health(&config).await, Ok(()));

    assert!(server.stop().await);
    let gone = check_health(&config).await.expect_err("no server");
    assert_eq!(
        gone.lines().count(),
        3,
        "the tools have no role here: {gone}"
    );
}

#[tokio::test]
async fn roles_at_one_address_share_a_listener() {
    let one = config(&[("PINLER_PROFILE", "desktop"), ("PINLER_DATA_DIR", "unused")]);
    let server = start(&one, ServerParts::default()).await.expect("a server");
    let addresses = [Role::Web, Role::Api, Role::Mcp].map(|role| server.address(role));
    assert!(addresses[0].is_some());
    assert!(addresses.iter().all(|address| *address == addresses[0]));
    assert_eq!(server.address(Role::Worker), None);
    server.stop().await;

    let api = config(&[("PINLER_ROLES", "api")]);
    let server = start(&api, ServerParts::default()).await.expect("a server");
    assert!(server.address(Role::Api).is_some());
    assert_eq!(server.address(Role::Web), None);
    assert_eq!(server.private_address(), None);
    server.stop().await;
}

#[tokio::test]
async fn the_background_runs_where_the_role_is_and_finishes() {
    for (roles, runs) in [("worker", true), ("api", false)] {
        let chores = Arc::new(Chores::default());
        let parts = ServerParts {
            background: vec![chores.clone()],
            ..ServerParts::default()
        };
        let config = config(&[("PINLER_ROLES", roles)]);
        let server = start(&config, parts).await.expect("a server");
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(server.stop().await);
        assert_eq!(chores.0.load(Ordering::SeqCst), runs, "{roles}");
    }
}

#[tokio::test]
async fn a_port_that_is_taken_names_its_setting() {
    let holder = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await;
    let holder = holder.expect("a listener");
    let port = holder.local_addr().expect("an address").port();
    let mut config = config(&[("PINLER_ROLES", "web")]);
    config.listen.web.port = port;
    let refused = start(&config, ServerParts::default()).await;
    let setting = "PINLER_WEB_PORT";
    let problem = refused.expect_err("the port is taken");
    assert_eq!(problem, StartError::PortTaken { port, setting });
    let sentence =
        format!("Port {port} is used by another program. Choose another one with PINLER_WEB_PORT.");
    assert_eq!(problem.to_string(), sentence);
}

#[tokio::test]
async fn the_app_is_served_from_its_folder_and_a_wrong_folder_stops_the_start() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("served");
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(folder.join("index.html"), "the app").expect("a file");
    let folder = folder.to_str().expect("a path");
    let config = |folder| config(&[("PINLER_WEB_DIR", folder)]);
    let server = start(&config(folder), ServerParts::default()).await;
    let server = server.expect("a server");
    let web = server.address(Role::Web).expect("an address");
    let page = get(web, "/reports").await;
    assert!(page.text.starts_with("the app"), "{}", page.text);
    assert!(page.text.contains("\"session\":\"none\""), "{}", page.text);
    assert_eq!(get(web, "/api/boot").await.status, StatusCode::OK);
    assert_eq!(get(web, "/v1/runs").await.status, StatusCode::NOT_FOUND);
    server.stop().await;

    let refused = start(&config("no such folder"), ServerParts::default()).await;
    let problem = refused.expect_err("no app").to_string();
    assert!(problem.contains("PINLER_WEB_DIR"), "{problem}");
}

#[tokio::test]
async fn the_app_is_told_the_ever_apps_the_installation_links_to() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ever-apps");
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(folder.join("index.html"), "the app").expect("a file");
    let folder = folder.to_str().expect("a path");
    let links = "works=https://works.example.com,shop=https://shop.example.com";
    let config = config(&[("PINLER_WEB_DIR", folder), ("PINLER_EVER_APP_LINKS", links)]);
    let server = start(&config, ServerParts::default()).await;
    let server = server.expect("a server");
    let web = server.address(Role::Web).expect("an address");
    let boot = get(web, "/api/boot").await.text;
    let apps = r#""everApps":{"works":"https://works.example.com/"}"#;
    assert!(boot.contains(apps), "{boot}");
    server.stop().await;
}

#[tokio::test]
async fn every_answer_has_a_number_to_find_it_by() {
    let server = start(&config(&[]), ServerParts::default())
        .await
        .expect("a server");
    let api = server.address(Role::Api).expect("an address");
    let answer = get(api, "/v1/nothing").await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert!(
        answer.text.contains("Cannot GET /v1/nothing"),
        "{}",
        answer.text
    );
    assert_eq!(answer.headers["x-request-id"].len(), 36);
    server.stop().await;
}

#[tokio::test]
async fn a_server_runs_until_it_is_told_to_stop_and_then_lets_its_work_finish() {
    let chores = Arc::new(Chores::default());
    let parts = ServerParts {
        background: vec![chores.clone()],
        ..ServerParts::default()
    };
    let (tell, told) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(async move {
        let stop = async {
            told.await.ok();
        };
        run(&config(&[]), parts, stop).await
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!running.is_finished(), "it runs until it is told");
    tell.send(()).expect("a running server");
    let ended = running.await.expect("an end");
    assert_eq!(ended, Ok(true));
    assert!(
        chores.0.load(Ordering::SeqCst),
        "the work was asked to finish"
    );
}
