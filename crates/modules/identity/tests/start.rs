// SPDX-License-Identifier: Apache-2.0
//! Starting without an account and the door of the demo, held to the answers of the old server: each test names the
//! recorded cases of `tests/golden/start` or `tests/golden/demo` it replays. The calculations ask for fewer bits than the
//! default where the count of bits is not what a test is about, so the tests solve them fast.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use ever_pinler_core::env::Env;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::ClientAddress;
use ever_pinler_mod_identity::IdentityModule;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, WorkspaceOrder};
use futures_util::future::join_all;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use time::Duration;

const APP: &str = "http://localhost:4311";
const START: &str = "/api/auth/anonymous";

struct Server {
    _database: TestDatabase,
    host: TestHost,
}

#[derive(Debug)]
struct Answered {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Answered {
    /// The value of the session cookie this answer set.
    fn session(&self) -> String {
        let cookie = self.headers.get(header::SET_COOKIE).expect("a cookie");
        let cookie = cookie.to_str().expect("a text");
        let value = cookie.trim_start_matches("pinler-id.session_token=");
        value.split(';').next().expect("a value").to_owned()
    }
}

/// A server where somebody signs in with a password, with these settings of its own.
async fn server(settings: &[(&str, &str)]) -> Server {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let mut values = vec![
        (
            "PINLER_AUTH_SECRET",
            "made-up-sign-in-secret-of-the-tests-00",
        ),
        ("PINLER_AUTH_SMTP_URL", "smtp://mail.example.test"),
        ("PINLER_AUTH_EMAIL_FROM", "Pinler <local@example.test>"),
        ("PINLER_ANONYMOUS_PROOF_BITS", "6"),
        ("PINLER_ANONYMOUS_DAILY_LIMIT", "20"),
    ];
    values.extend_from_slice(settings);
    let values: HashMap<String, String> = values
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(values)
        .declared(&IdentityModule.manifest().env)
        .expect("the settings");
    let host = TestHost::new(database.app().await)
        .env(env)
        .public_url(APP.parse().expect("an address"));
    Server {
        _database: database,
        host,
    }
}

fn v4(last: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(198, 51, 100, last))
}

impl Server {
    async fn send(
        &self,
        from: IpAddr,
        method: Method,
        path: &str,
        body: Option<&str>,
        headers: &[(&str, &str)],
    ) -> Answered {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let body = body.map_or_else(Body::empty, |body| Body::from(body.to_owned()));
        let mut request = request.body(body).expect("a request");
        request
            .extensions_mut()
            .insert(ClientAddress(from.to_canonical()));
        let answer = self.host.send(&IdentityModule, None, request).await;
        let status = answer.status();
        let headers = answer.headers().clone();
        let bytes = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Answered {
            status,
            headers,
            body,
        }
    }

    /// A calculation, as the home page asks for it.
    async fn calculation(&self, from: IpAddr) -> (String, u32) {
        let asked = self.send(from, Method::GET, START, None, &[]).await;
        assert_eq!(asked.status, StatusCode::OK, "{asked:?}");
        let challenge = asked.body["challenge"].as_str().expect("a challenge");
        let bits = asked.body["bits"].as_u64().expect("bits");
        (challenge.to_owned(), u32::try_from(bits).expect("bits"))
    }

    /// Sends a start as the page of the app does, with these members and maybe a cookie.
    async fn post(&self, from: IpAddr, body: &Value, cookie: Option<&str>) -> Answered {
        let cookie = cookie.map(|value| format!("pinler-id.session_token={value}"));
        let mut headers = vec![("origin", APP), ("content-type", "application/json")];
        if let Some(cookie) = cookie.as_deref() {
            headers.push(("cookie", cookie));
        }
        let body = body.to_string();
        self.send(from, Method::POST, START, Some(&body), &headers)
            .await
    }

    /// A calculation, solved and sent.
    async fn start(&self, from: IpAddr) -> Answered {
        let (challenge, bits) = self.calculation(from).await;
        let proof = solve(&challenge, bits);
        self.post(from, &json!({"challenge": challenge, "proof": proof}), None)
            .await
    }

    async fn who(&self, session: &str) -> Answered {
        let named = format!("PinlerSession {session}");
        let headers = [("authorization", named.as_str())];
        self.send(v4(1), Method::GET, "/v1/auth/session", None, &headers)
            .await
    }

    fn later(&self, by: Duration) {
        self.host.clock().advance(by);
    }
}

/// A proof with at least this many zero bits in front, found by counting.
fn solve(challenge: &str, bits: u32) -> String {
    let solves = |proof: &String| {
        let digest = Sha256::digest(format!("{challenge}:{proof}"));
        zero_bits(&digest) >= bits
    };
    (0..u64::MAX)
        .map(|number| format!("{number:x}"))
        .find(solves)
        .expect("a proof")
}

fn zero_bits(digest: &[u8]) -> u32 {
    let mut bits = 0;
    for byte in digest {
        if *byte != 0 {
            return bits + byte.leading_zeros();
        }
        bits += 8;
    }
    bits
}

fn code(answer: &Answered) -> &str {
    answer.body["code"].as_str().expect("a code")
}

fn message(answer: &Answered) -> &str {
    answer.body["message"].as_str().expect("a message")
}

/// The recorded cases of `start/start.json` from "a visitor starts" to "the same calculation in another browser".
#[tokio::test]
async fn a_visitor_starts_with_a_calculation_once() {
    let server = server(&[("PINLER_ANONYMOUS_PROOF_BITS", "16")]).await;
    let (challenge, bits) = server.calculation(v4(10)).await;
    assert_eq!(bits, 16);
    let solved = json!({"challenge": challenge, "proof": solve(&challenge, bits)});
    let started = server.post(v4(10), &solved, None).await;
    assert_eq!(started.status, StatusCode::CREATED, "{started:?}");
    let cookie = started.headers.get(header::SET_COOKIE).expect("a cookie");
    let cookie = cookie.to_str().expect("a text");
    assert!(
        cookie.ends_with("; Max-Age=604800; Path=/; HttpOnly; SameSite=Lax"),
        "{cookie}"
    );
    let ends = "2026-03-09T09:00:00.000Z";
    assert_eq!(
        started.body,
        json!({"status": "created", "expiresAt": ends})
    );
    let session = started.session();
    let who = server.who(&session).await;
    let id = who.body["userId"].as_str().expect("an id");
    let tenant = format!("user:{id}");
    assert_eq!(
        who.body,
        json!({"userId": id, "tenant": tenant, "anonymous": true, "expiresAt": ends})
    );
    let again = server.post(v4(10), &solved, Some(&session)).await;
    assert_eq!(
        (again.status, again.body),
        (StatusCode::CREATED, json!({"status": "existing"}))
    );
    let elsewhere = server.post(v4(11), &solved, None).await;
    assert_eq!(
        (elsewhere.status, message(&elsewhere)),
        (
            StatusCode::BAD_REQUEST,
            "This start link was already used. Start again from the home page."
        )
    );
}

/// The recorded cases "a member the body may not carry", "a body that is a list" and "a start from another site" of
/// `start/start.json`, and the installation of `identity/switched-off.json` where nobody signs in.
#[tokio::test]
async fn a_start_is_refused_as_before() {
    let server = server(&[]).await;
    let (challenge, _) = server.calculation(v4(12)).await;
    let extra = json!({"challenge": challenge, "proof": "abc", "name": "Visitor"});
    let refused = server.post(v4(12), &extra, None).await;
    assert_eq!(
        (refused.status, message(&refused)),
        (StatusCode::BAD_REQUEST, "Invalid start request.")
    );
    let list = server.post(v4(12), &json!([]), None).await;
    assert_eq!(
        (list.status, message(&list)),
        (StatusCode::BAD_REQUEST, "Invalid start request.")
    );
    let body = json!({"challenge": challenge, "proof": "abc"}).to_string();
    let foreign = [
        ("origin", "https://other.example.test"),
        ("content-type", "application/json"),
    ];
    let elsewhere = server
        .send(v4(12), Method::POST, START, Some(&body), &foreign)
        .await;
    assert_eq!(
        (elsewhere.status, message(&elsewhere)),
        (StatusCode::FORBIDDEN, "Invalid sign-in origin.")
    );
    let off = "Starting without an account is unavailable. Sign in or create an account.";
    for settings in [
        vec![("PINLER_ANONYMOUS_START", "false")],
        vec![
            ("PINLER_AUTH_EMAIL_PASSWORD", "false"),
            ("PINLER_AUTH_MAGIC_LINK", "false"),
        ],
    ] {
        let closed = self::server(&settings).await;
        let asked = closed.send(v4(12), Method::GET, START, None, &[]).await;
        assert_eq!(
            (asked.status, message(&asked)),
            (StatusCode::NOT_FOUND, off)
        );
        let started = closed
            .post(v4(12), &json!({"challenge": "x", "proof": "y"}), None)
            .await;
        assert_eq!(
            (started.status, message(&started)),
            (StatusCode::NOT_FOUND, off)
        );
    }
}

/// The recorded cases of `start/network-limits.json`: 3 starts an hour and 10 a day from one network, an IPv6 /64 as
/// one network, and an IPv4 address written as IPv6 as the IPv4 address.
#[tokio::test]
async fn one_network_starts_three_an_hour_and_ten_a_day() {
    let server = server(&[]).await;
    let full = "Too many new workspaces from this network. Sign in, or try again later.";
    let refused = |answer: &Answered| {
        (
            answer.status,
            code(answer).to_owned(),
            message(answer).to_owned(),
        )
    };
    let too_many = (
        StatusCode::TOO_MANY_REQUESTS,
        "ANONYMOUS_START_LIMIT".to_owned(),
        full.to_owned(),
    );
    for _ in 0..3 {
        assert_eq!(server.start(v4(20)).await.status, StatusCode::CREATED);
    }
    assert_eq!(refused(&server.start(v4(20)).await), too_many);
    let in_one_64 = |last: u16| IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 1, 2, last, 0, 0, 1));
    for last in 0..3 {
        assert_eq!(
            server.start(in_one_64(last)).await.status,
            StatusCode::CREATED
        );
    }
    assert_eq!(refused(&server.start(in_one_64(0xffff)).await), too_many);
    let next_64 = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 1, 3, 0, 0, 0, 1));
    assert_eq!(server.start(next_64).await.status, StatusCode::CREATED);
    let mapped = IpAddr::V6(Ipv4Addr::new(198, 51, 100, 20).to_ipv6_mapped());
    assert_eq!(refused(&server.start(mapped).await), too_many);
    for _ in 0..2 {
        server.later(Duration::HOUR);
        for _ in 0..3 {
            assert_eq!(server.start(v4(20)).await.status, StatusCode::CREATED);
        }
    }
    server.later(Duration::HOUR);
    assert_eq!(
        server.start(v4(20)).await.status,
        StatusCode::CREATED,
        "the 10th of the day"
    );
    assert_eq!(refused(&server.start(v4(20)).await), too_many, "the 11th");
    server.later(Duration::DAY);
    assert_eq!(server.start(v4(20)).await.status, StatusCode::CREATED);
}

/// The recorded case of `start/daily-limit.json` with a smaller limit: when the day had as many starts as the operator
/// allows, nobody starts until a day after the first of them; a limit of 0 closes the door.
#[tokio::test]
async fn the_day_has_a_limit_for_all_networks() {
    let server = server(&[("PINLER_ANONYMOUS_DAILY_LIMIT", "4")]).await;
    for network in 31..35 {
        assert_eq!(server.start(v4(network)).await.status, StatusCode::CREATED);
    }
    let paused = server.start(v4(35)).await;
    let message = "New workspaces are paused for today. Sign in, or try again tomorrow.";
    assert_eq!(
        (paused.status, code(&paused), self::message(&paused)),
        (
            StatusCode::TOO_MANY_REQUESTS,
            "ANONYMOUS_START_LIMIT",
            message
        )
    );
    server.later(Duration::DAY);
    assert_eq!(server.start(v4(35)).await.status, StatusCode::CREATED);
    let closed = self::server(&[("PINLER_ANONYMOUS_DAILY_LIMIT", "0")]).await;
    assert_eq!(
        closed.start(v4(36)).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
}

/// Starts sent at the same moment count one after the other, so one network never gets more than its 3.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn starts_at_the_same_moment_keep_to_the_limit() {
    let server = server(&[]).await;
    let mut solved = Vec::new();
    for _ in 0..8 {
        let (challenge, bits) = server.calculation(v4(40)).await;
        let proof = solve(&challenge, bits);
        solved.push(json!({"challenge": challenge, "proof": proof}));
    }
    let starts = solved.iter().map(|body| server.post(v4(40), body, None));
    let answers = join_all(starts).await;
    let created = answers
        .iter()
        .filter(|answer| answer.status == StatusCode::CREATED);
    assert_eq!(created.count(), 3, "{answers:?}");
}

/// The recorded cases of `start/lifetime.json`: the visitor is in until the moment seven days end, then nobody; the
/// hourly sweep erases the workspace.
#[tokio::test]
async fn a_visitor_lasts_seven_days_and_then_goes() {
    let server = server(&[]).await;
    let started = server.start(v4(60)).await;
    let session = started.session();
    server.later(Duration::days(7) - Duration::SECOND);
    assert_eq!(server.who(&session).await.status, StatusCode::OK);
    server.later(Duration::SECOND);
    assert_eq!(
        server.who(&session).await.status,
        StatusCode::OK,
        "at exactly 7 days"
    );
    server.later(Duration::SECOND);
    let gone = server.who(&session).await;
    assert_eq!(
        (gone.status, message(&gone)),
        (StatusCode::UNAUTHORIZED, "Sign in to your workspace.")
    );
    let cx = server.host.context(&IdentityModule);
    let tasks = IdentityModule.tasks();
    let sweep = tasks.first().expect("the sweep");
    assert_eq!(sweep.every, std::time::Duration::from_hours(1));
    assert_eq!(server.host.orders(), []);
    sweep.handler.run(&cx).await.expect("swept");
    let erased = server.host.orders();
    assert!(
        matches!(erased.as_slice(), [WorkspaceOrder::Erase(_)]),
        "{erased:?}"
    );
    assert_eq!(server.who(&session).await.status, StatusCode::UNAUTHORIZED);
    sweep
        .handler
        .run(&cx)
        .await
        .expect("a second turn finds nothing");
}

/// The recorded case "the demo and its roles" of `demo/demo.json`, and "an installation that is no demo" of
/// `demo/no-demo.json`: the sign-in card reads the roles and the hours between resets before anybody is signed in.
#[tokio::test]
async fn the_demo_names_its_roles_and_any_other_installation_has_none() {
    let demo = server(&[
        ("PINLER_DEMO", "true"),
        (
            "PINLER_DEMO_SECRET",
            "made-up-demo-secret-of-the-golden-files-0",
        ),
        ("PINLER_DEMO_RESET_HOURS", "1"),
    ])
    .await;
    let asked = demo
        .send(v4(20), Method::GET, "/v1/demo", None, &[("origin", APP)])
        .await;
    assert_eq!(asked.status, StatusCode::OK, "{asked:?}");
    assert_eq!(
        asked
            .headers
            .get(header::CACHE_CONTROL)
            .expect("a cache rule"),
        "no-store"
    );
    let role = |id: &str, label: &str, description: &str| json!({"id": id, "label": label, "description": description});
    assert_eq!(
        asked.body,
        json!({"resetHours": 1, "roles": [
            role("marketing-lead", "Marketing lead", "Follows how AI answers and search results describe one outdoor gear brand."),
            role("agency-strategist", "Agency strategist", "Researches three client sites and shares one combined report."),
            role("founder", "Founder", "Launches an open-source tool and lists it in directories."),
        ]})
    );

    let other = server(&[]).await;
    let asked = other
        .send(v4(20), Method::GET, "/v1/demo", None, &[("origin", APP)])
        .await;
    assert_eq!(
        (asked.status, message(&asked)),
        (StatusCode::NOT_FOUND, "This deployment is not a demo.")
    );
    assert_eq!(
        asked
            .headers
            .get(header::CACHE_CONTROL)
            .expect("a cache rule"),
        "no-store"
    );
}
