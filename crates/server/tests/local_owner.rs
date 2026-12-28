// SPDX-License-Identifier: Apache-2.0
//! A server on the computer of one person: who gets in, and what a page of another site cannot do.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod common;

use std::net::SocketAddr;
use std::path::Path;
use std::process::Command;

use axum::body::Body;
use axum::http::Request;
use ever_pinler_server::{
    Config, DataFolder, NotOpened, Role, Running, ServerParts, StartError, invite, start,
};
use ever_pinler_test_utils::two_workspaces;
use serde_json::Value;

use crate::common::{Answer, config, place, private, send};

/// A desktop with its app and its files in a folder of the test.
fn settings(name: &str) -> Config {
    let place = place(name);
    std::fs::write(place.join("index.html"), "<head></head>the app").expect("a file");
    let place = place.to_str().expect("a path");
    config(&[
        ("PINLER_PROFILE", "desktop"),
        ("PINLER_WEB_DIR", place),
        ("PINLER_DATA_DIR", place),
    ])
}

fn parts() -> ServerParts {
    let [workspace, _] = two_workspaces();
    ServerParts {
        local_workspace: Some(workspace),
        ..ServerParts::default()
    }
}

struct Desktop {
    server: Running,
    at: SocketAddr,
    folder: DataFolder,
}

async fn desktop(name: &str) -> Desktop {
    let settings = settings(name);
    let server = start(&settings, parts()).await.expect("a server");
    Desktop {
        at: server.address(Role::Web).expect("an address"),
        folder: settings.data_folder.expect("a folder"),
        server,
    }
}

async fn ask(at: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)]) -> Answer {
    let mut request = Request::builder().method(method).uri(path);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    send(at, request.body(Body::empty()).expect("a request")).await
}

fn member<'a>(document: &'a Value, name: &str) -> &'a str {
    document[name].as_str().expect("a text")
}

/// The path of a launch address.
async fn invited(desktop: &Desktop) -> String {
    let invitation = invite(&desktop.folder).await.expect("an invitation");
    assert_eq!(invitation.base_url, format!("http://{}", desktop.at));
    assert_eq!(invitation.expires_in_s, 60);
    let address = invitation.address.reveal();
    let path = address.strip_prefix(&invitation.base_url);
    path.expect("an address of the app").to_owned()
}

async fn open(at: SocketAddr, path: &str) -> Option<String> {
    let answer = ask(at, "GET", path, &[]).await;
    assert_eq!(answer.status, 303);
    assert_eq!(answer.headers["location"], "/");
    assert_eq!(answer.headers["cache-control"], "no-store");
    let cookie = answer.headers.get("set-cookie")?.to_str().expect("a text");
    Some(cookie.split(';').next().expect("a pair").to_owned())
}

#[tokio::test]
async fn the_launch_address_signs_one_browser_in() {
    let desktop = desktop("signs-in").await;
    let at = desktop.at;
    let path = invited(&desktop).await;
    // A program that only looks at the address does not use it up.
    assert_eq!(ask(at, "HEAD", &path, &[]).await.status, 303);
    let cookie = open(at, &path).await.expect("a cookie");
    assert_eq!(open(at, &path).await, None, "it works once");

    let boot = async |cookie: &str| {
        let answer = ask(at, "GET", "/api/boot", &[("cookie", cookie)]).await;
        serde_json::from_str::<Value>(&answer.text).expect("a document")
    };
    let mine = boot(&cookie).await;
    assert_eq!(member(&mine, "session"), "local");
    assert_eq!(mine["member"]["role"], "owner");
    assert_eq!(mine["signIn"]["launchAddress"], true);
    assert_eq!(
        member(&boot("pinler_session=invented").await, "session"),
        "none"
    );

    let origin = format!("http://{at}");
    let headers = [("cookie", cookie.as_str()), ("origin", origin.as_str())];
    assert_eq!(
        ask(at, "DELETE", "/api/session", &headers).await.status,
        200
    );
    assert_eq!(member(&boot(&cookie).await, "session"), "none");
    desktop.server.stop().await;
}

#[tokio::test]
async fn a_request_must_ask_for_this_computer_and_a_change_must_come_from_the_app() {
    let Desktop { server, at, .. } = desktop("addresses").await;
    let localhost = format!("localhost:{}", at.port());
    let other_port = "127.0.0.1:1";
    for path in ["/", "/health", "/v1/runs", "/api/boot"] {
        let own = ask(at, "GET", path, &[("host", &localhost)]).await;
        assert_ne!(own.status, 403, "{path}");
        for host in ["pinler.example.com", other_port, "localhost"] {
            let refused = ask(at, "GET", path, &[("host", host)]).await;
            assert_eq!(refused.status, 403, "{host}{path}");
            let problem = serde_json::from_str(&refused.text).expect("a problem");
            assert_eq!(member(&problem, "code"), "wrong_host");
        }
    }
    for origin in ["https://www.pinler.com", "http://localhost:3000", "null"] {
        for method in ["POST", "OPTIONS"] {
            let refused = ask(at, method, "/v1/runs", &[("origin", origin)]).await;
            assert_eq!(refused.status, 403, "{method} {origin}");
            let shared = refused.headers.contains_key("access-control-allow-origin");
            assert!(!shared, "{method} {origin}");
        }
    }
    // A program names no site.
    assert_eq!(ask(at, "POST", "/v1/runs", &[]).await.status, 404);
    server.stop().await;
}

#[tokio::test]
async fn it_listens_where_no_other_computer_can_reach_it() {
    for host in ["0.0.0.0", "192.0.2.7", "::"] {
        let mut settings = settings("not-local");
        settings.listen.mcp.host = host.to_owned();
        let refused = start(&settings, parts()).await;
        let host = host.to_owned();
        assert_eq!(
            refused.expect_err("it is not local"),
            StartError::NotLocal { host }
        );
    }
}

#[tokio::test]
async fn only_whoever_reads_the_folder_is_let_in() {
    let desktop = desktop("folder").await;
    let stranger = DataFolder::at(place("stranger"));
    assert_eq!(invite(&stranger).await, Err(NotOpened::NotRunning));

    // The same address with a key of its own.
    let places = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let run = std::fs::read(places.join("folder/run/server.json")).expect("a note");
    let strange = places.join("stranger");
    for (name, text) in [
        ("run/server.json", run.as_slice()),
        ("secrets/local-access-key", b"made up"),
    ] {
        let file = strange.join(name);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        std::fs::write(file, text).expect("a file");
    }
    assert_eq!(
        invite(&stranger).await,
        Err(NotOpened::SomebodyElse(desktop.at))
    );
    let asked = ask(desktop.at, "GET", "/v1/local/launch", &[]).await;
    assert_eq!(asked.status, 404);

    desktop.server.stop().await;
    assert_eq!(invite(&desktop.folder).await, Err(NotOpened::NotRunning));
}

#[tokio::test]
async fn a_program_that_took_the_port_is_not_believed() {
    let desktop = desktop("impostor").await;
    let note = Path::new(env!("CARGO_TARGET_TMPDIR")).join("impostor/run/server.json");
    let text = std::fs::read_to_string(&note).expect("a note");
    desktop.server.stop().await;

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("a port");
    let at = listener.local_addr().expect("an address");
    std::fs::write(
        &note,
        text.replace(&desktop.at.to_string(), &at.to_string()),
    )
    .expect("a note");
    let answer = r#"{"launch":"x","expires_in_s":60,"proof":"x"}"#;
    let impostor = axum::Router::new().fallback(move || async move { answer });
    tokio::spawn(async move { axum::serve(listener, impostor).await });
    assert_eq!(
        invite(&desktop.folder).await,
        Err(NotOpened::SomebodyElse(at))
    );
}

#[tokio::test]
async fn an_installation_with_accounts_lets_nobody_in_this_way() {
    let settings = settings("accounts");
    let server = start(&settings, ServerParts::default())
        .await
        .expect("a server");
    let at = server.address(Role::Web).expect("an address");
    let folder = settings.data_folder.expect("a folder");
    assert_eq!(invite(&folder).await, Err(NotOpened::NotRunning));
    let page = ask(at, "GET", "/launch/x", &[]).await;
    assert!(page.text.contains("the app"), "{}", page.text);
    server.stop().await;
}

#[test]
fn the_command_says_when_no_server_runs() {
    let mut program = Command::new(env!("CARGO_BIN_EXE_ever-pinler-server"));
    program.args(["open", "--no-browser", "--json"]);
    let ended = program.env("PINLER_DATA_DIR", place("command")).output();
    let ended = ended.expect("the program");
    assert_eq!(ended.status.code(), Some(10));
    assert_eq!(ended.stdout, b"");
    let said = String::from_utf8_lossy(&ended.stderr);
    assert_eq!(
        said.trim(),
        "Ever Pinler does not run on this computer. Start it first."
    );
}

#[tokio::test]
async fn a_connection_that_stays_open_must_come_from_the_app() {
    let Desktop { server, at, .. } = desktop("upgrade").await;
    let own = format!("http://{at}");
    for (origin, status) in [("https://www.pinler.com", 403), (own.as_str(), 200)] {
        let headers = [("origin", origin), ("upgrade", "websocket")];
        let answer = ask(at, "GET", "/", &headers).await;
        assert_eq!(answer.status, status, "{origin}");
    }
    server.stop().await;
}

#[tokio::test]
async fn the_private_address_answers_a_request_for_this_computer_only() {
    let mut settings = settings("private");
    settings.listen.private = Some(private());
    let server = start(&settings, parts()).await.expect("a server");
    let at = server.private_address().expect("a private address");
    assert_eq!(ask(at, "GET", "/version", &[]).await.status, 200);
    for path in ["/version", "/metrics", "/ready"] {
        let refused = ask(at, "GET", path, &[("host", "pinler.example.com")]).await;
        assert_eq!(refused.status, 403, "{path}");
        let problem = serde_json::from_str(&refused.text).expect("a problem");
        assert_eq!(member(&problem, "code"), "wrong_host");
    }
    server.stop().await;
}

/// On Windows the folder of the person keeps others out.
#[cfg(unix)]
#[tokio::test]
async fn only_the_person_reads_the_key_of_the_installation() {
    use std::os::unix::fs::PermissionsExt as _;
    let desktop = desktop("key-mode").await;
    let places = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let key = places.join("key-mode/secrets/local-access-key");
    let mode = std::fs::metadata(key)
        .expect("the key")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");
    desktop.server.stop().await;
}
