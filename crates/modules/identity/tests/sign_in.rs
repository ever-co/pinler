// SPDX-License-Identifier: Apache-2.0
//! Signing up, proving an address, signing in with a password or a link in a mail, a new password and signing out,
//! held to the answers of the old server: each test names the recorded cases of `tests/golden/identity` it replays.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::{ClientAddress, FailureLog};
use ever_pinler_mail_api::{Mail, Message, MessageId, SenderState, Sent};
use ever_pinler_mod_identity::IdentityModule;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, WorkspaceOrder};
use futures_util::future::join_all;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use time::Duration;
use url::Url;

const APP: &str = "http://localhost:4311";
const SECRET: &str = "made-up-sign-in-secret-of-the-tests-00";
const PASSWORD: &str = "twelve chars";
/// The password of somebody else who signs up with the same address.
const OTHER_PASSWORD: &str = "somebody else's";
/// The password chosen after the proof of an address that had two sign-ups.
const CHOSEN: &str = "chosen at last";

/// A mail server that keeps what it is given, or is down.
#[derive(Clone, Default)]
struct MailBox {
    kept: Arc<Mutex<Vec<Message>>>,
    down: Arc<AtomicBool>,
}

#[async_trait]
impl Mail for MailBox {
    async fn send(&self, _: &Call, message: Message) -> Answer<Sent> {
        if self.down.load(Ordering::SeqCst) {
            return Err(CallError::retry(
                "not_reached",
                "the made-up mail server is down",
            ));
        }
        let accepted = message.to.clone();
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(message);
        let message_id = MessageId::new("made-up", "example.test").expect("an id");
        Ok(Sent {
            message_id,
            accepted,
            rejected: Vec::new(),
        })
    }

    async fn senders(&self, _: &Call, _: Nothing) -> Answer<Vec<SenderState>> {
        Ok(Vec::new())
    }
}

impl MailBox {
    /// The mails, once no more come: most go out after the answer.
    async fn messages(&self) -> Vec<Message> {
        let mut seen = usize::MAX;
        for _ in 0..100 {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            let now = self.kept().len();
            if now == seen {
                break;
            }
            seen = now;
        }
        self.kept()
    }

    fn kept(&self) -> Vec<Message> {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The link of the last mail: its last line.
    async fn last_link(&self) -> String {
        let last = self.messages().await.pop().expect("a mail");
        last.text.lines().last().expect("a link").to_owned()
    }
}

/// What came back.
#[derive(Debug)]
struct Answered {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
    /// What the log got beside a failure, shown where a test fails.
    #[expect(dead_code, reason = "read only by the debug form of a failed test")]
    log: Option<String>,
}

impl Answered {
    fn header(&self, name: header::HeaderName) -> Option<&str> {
        self.headers
            .get(name)
            .map(|value| value.to_str().expect("a text"))
    }

    fn cookies(&self) -> Vec<&str> {
        let all = self.headers.get_all(header::SET_COOKIE).iter();
        all.map(|value| value.to_str().expect("a text")).collect()
    }

    /// The value of the session cookie this answer set.
    fn session(&self) -> String {
        let cookie = self
            .cookies()
            .into_iter()
            .find(|one| one.starts_with("pinler-id.session_token="));
        let cookie = cookie.expect("a session cookie");
        let value = cookie.trim_start_matches("pinler-id.session_token=");
        value.split(';').next().expect("a value").to_owned()
    }
}

struct Server {
    _database: TestDatabase,
    host: TestHost,
    mail: MailBox,
    networks: AtomicU8,
}

/// The ways to sign in of the recordings, or none of them.
async fn server(on: bool) -> Server {
    server_with(on, &[]).await
}

/// The same, with these settings beside its own.
async fn server_with(on: bool, more: &[(&str, &str)]) -> Server {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let mail = MailBox::default();
    let is_on = on.to_string();
    let values = [
        ("PINLER_AUTH_SECRET", SECRET),
        ("PINLER_AUTH_SMTP_URL", "smtp://mail.example.test"),
        ("PINLER_AUTH_EMAIL_FROM", "Pinler <local@example.test>"),
        ("PINLER_AUTH_EMAIL_PASSWORD", is_on.as_str()),
        ("PINLER_AUTH_MAGIC_LINK", is_on.as_str()),
        ("PINLER_ANONYMOUS_PROOF_BITS", "6"),
    ];
    let values = values.iter().chain(more);
    let values: HashMap<String, String> = values
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(values);
    let env = env
        .declared(&IdentityModule.manifest().env)
        .expect("the settings");
    let offered: Arc<dyn Mail> = Arc::new(mail.clone());
    let host = TestHost::new(database.app().await)
        .env(env)
        .public_url(APP.parse().expect("an address"))
        .offer::<dyn Mail>(offered);
    Server {
        _database: database,
        host,
        mail,
        networks: AtomicU8::new(1),
    }
}

impl Server {
    /// A request from a network of its own, so no limit counts it with another.
    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> Answered {
        let network = self.networks.fetch_add(1, Ordering::SeqCst);
        let network = IpAddr::V4(Ipv4Addr::new(198, 18, 1, network));
        self.send_from(network, method, path, body, headers).await
    }

    async fn send_from(
        &self,
        network: IpAddr,
        method: Method,
        path: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> Answered {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::ORIGIN, APP);
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let mut request = request.body(body).expect("a request");
        request.extensions_mut().insert(ClientAddress(network));
        let answer = self.host.send(&IdentityModule, None, request).await;
        let status = answer.status();
        let headers = answer.headers().clone();
        let log = answer
            .extensions()
            .get::<FailureLog>()
            .map(|log| log.0.clone());
        let bytes = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Answered {
            status,
            headers,
            body,
            log,
        }
    }

    async fn post(&self, path: &str, body: Value) -> Answered {
        self.send(Method::POST, path, Some(body), &[]).await
    }

    async fn post_with(&self, path: &str, body: Value, session: &str) -> Answered {
        let cookie = format!("pinler-id.session_token={session}");
        let headers = [("cookie", cookie.as_str())];
        self.send(Method::POST, path, Some(body), &headers).await
    }

    async fn get(&self, path: &str) -> Answered {
        self.send(Method::GET, path, None, &[]).await
    }

    /// `GET /api/auth/list-accounts` as the page of the settings asks it, with the session cookie.
    async fn ways_in(&self, session: &str) -> Answered {
        let cookie = format!("pinler-id.session_token={session}");
        let headers = [("cookie", cookie.as_str())];
        self.send(Method::GET, "/api/auth/list-accounts", None, &headers)
            .await
    }

    /// `GET /v1/auth/session` as a program asks it, with the session in its `Authorization` header.
    async fn who(&self, session: &str) -> Answered {
        let named = format!("PinlerSession {session}");
        let headers = [("authorization", named.as_str())];
        self.send(Method::GET, "/v1/auth/session", None, &headers)
            .await
    }

    /// The path and query of the last link mailed, as a browser opens it.
    async fn opened_link(&self) -> String {
        let link = Url::parse(&self.mail.last_link().await).expect("a link");
        let query = link.query().map_or_default(|query| format!("?{query}"));
        format!("{}{query}", link.path())
    }

    fn later(&self, by: Duration) {
        self.host.clock().advance(by);
    }

    async fn sign_up(&self, name: &str, address: &str) -> Answered {
        self.sign_up_with(name, address, PASSWORD).await
    }

    async fn sign_up_with(&self, name: &str, address: &str, password: &str) -> Answered {
        let body =
            json!({"name": name, "email": address, "password": password, "callbackURL": "/"});
        self.post("/api/auth/sign-up/email", body).await
    }

    async fn sign_in(&self, address: &str, password: &str) -> Answered {
        let body = json!({"email": address, "password": password});
        self.post("/api/auth/sign-in/email", body).await
    }

    /// A person who signed up and proved the address, with the session the proof opened.
    async fn proven(&self, name: &str, address: &str) -> String {
        let joined = self.sign_up(name, address).await;
        assert_eq!(joined.status, StatusCode::OK, "{joined:?}");
        let proved = self.get(&self.opened_link().await).await;
        assert_eq!(proved.status, StatusCode::FOUND);
        proved.session()
    }
}

impl Server {
    /// A visitor who started without an account, with their session.
    async fn visitor(&self) -> String {
        let asked = self.get("/api/auth/anonymous").await;
        let challenge = asked.body["challenge"].as_str().expect("a challenge");
        let bits = asked.body["bits"].as_u64().expect("bits");
        let solves = |proof: &String| {
            let digest = Sha256::digest(format!("{challenge}:{proof}"));
            let zeros = digest.iter().position(|byte| *byte != 0).expect("a one");
            let bits_of = |at: usize| u64::from(digest[at].leading_zeros());
            u64::try_from(zeros * 8).expect("bits") + bits_of(zeros) >= bits
        };
        let proof = (0..u64::MAX)
            .map(|number| format!("{number:x}"))
            .find(solves);
        let body = json!({"challenge": challenge, "proof": proof.expect("a proof")});
        let started = self.post("/api/auth/anonymous", body).await;
        assert_eq!(started.status, StatusCode::CREATED, "{started:?}");
        started.session()
    }

    /// A request with this session cookie.
    async fn with_cookie(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        session: &str,
    ) -> Answered {
        let cookie = format!("pinler-id.session_token={session}");
        let headers = [("cookie", cookie.as_str())];
        self.send(method, path, body, &headers).await
    }

    /// The moves of a workspace into another that were ordered, as pairs.
    fn moves(&self) -> Vec<(WorkspaceId, WorkspaceId)> {
        let orders = self.host.orders().into_iter();
        let moves = orders.filter_map(|order| match order {
            WorkspaceOrder::Move { from, to } => Some((from, to)),
            _ => None,
        });
        moves.collect()
    }
}

fn message(answer: &Answered) -> &str {
    answer.body["message"].as_str().expect("a message")
}

fn code(answer: &Answered) -> &str {
    answer.body["code"].as_str().expect("a code")
}

/// The recorded cases "a password of 11 characters" to "the same address before it is proven" of
/// `identity/password.json`, but a second sign-up of an address that is not proven mails a new link (T833).
#[tokio::test]
async fn a_sign_up_keeps_to_the_rules_and_tells_nobody_who_has_an_account() {
    let server = server(true).await;
    let path = "/api/auth/sign-up/email";
    let with = |password: &str| json!({"name": "Ana Lima", "email": "ana@example.test", "callbackURL": "/", "password": password});
    let short = server.post(path, with("ppppppppppp")).await;
    assert_eq!(
        (short.status, code(&short), message(&short)),
        (
            StatusCode::BAD_REQUEST,
            "PASSWORD_TOO_SHORT",
            "Password too short"
        )
    );
    let long = server.post(path, with(&"p".repeat(129))).await;
    assert_eq!(
        (code(&long), message(&long)),
        ("PASSWORD_TOO_LONG", "Password too long")
    );
    let body = json!({"name": "Ana Lima", "email": "not-an-address", "callbackURL": "/", "password": PASSWORD});
    let no_address = server.post(path, body).await;
    assert_eq!(
        (code(&no_address), message(&no_address)),
        ("VALIDATION_ERROR", "[body.email] Invalid email address")
    );
    let no_name = server
        .post(
            path,
            json!({"email": "noname@example.test", "password": PASSWORD}),
        )
        .await;
    let expected = "[body.name] Invalid input: expected string, received undefined";
    assert_eq!(message(&no_name), expected);
    let joined = server.post(path, with(&"p".repeat(128))).await;
    assert_eq!(joined.status, StatusCode::OK);
    assert_eq!(joined.body["token"], Value::Null);
    assert_eq!(joined.body["user"]["emailVerified"], false);
    assert_eq!(joined.body["user"]["createdAt"], "2026-03-02T09:00:00.000Z");
    let mails = server.mail.messages().await;
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].subject, "Verify your Pinler email address");
    let link = format!("{APP}/api/auth/verify-email?token=");
    assert!(
        mails[0]
            .text
            .starts_with("Confirm this email address to open your research workspace.\n\n")
    );
    assert!(server.mail.last_link().await.starts_with(&link));
    assert!(server.mail.last_link().await.ends_with("&callbackURL=%2F"));
    let again = server.post(path, with("another password")).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_ne!(again.body["user"]["id"], joined.body["user"]["id"]);
    assert_eq!(
        server.mail.messages().await.len(),
        2,
        "a new link for an address that is not proven"
    );
    server.proven("Bea Lima", "bea@example.test").await;
    let bea = json!({"name": "Bea Lima", "email": "bea@example.test", "callbackURL": "/", "password": PASSWORD});
    let known = server.post(path, bea).await;
    assert_eq!(known.status, StatusCode::OK);
    assert_eq!(
        server.mail.messages().await.len(),
        3,
        "no mail for an address that has an account"
    );
}

/// T833: a second sign-up before the proof mails a new link and the older one stops working. No password of either
/// sign-up opens the account; the newest link signs in and leads to the page that sets one.
#[tokio::test]
async fn a_second_sign_up_keeps_no_password_and_only_the_newest_link_works() {
    let server = server(true).await;
    server.sign_up("Ana Lima", "ana@example.test").await;
    let first = server.opened_link().await;
    let theirs = server
        .sign_up_with("Somebody Else", "ana@example.test", OTHER_PASSWORD)
        .await;
    assert_eq!(theirs.status, StatusCode::OK);
    assert_eq!(theirs.body["user"]["emailVerified"], false);
    assert_eq!(server.mail.messages().await.len(), 2, "a new link");
    let newest = server.opened_link().await;
    for password in [PASSWORD, OTHER_PASSWORD] {
        let early = server.sign_in("ana@example.test", password).await;
        assert_eq!(code(&early), "INVALID_EMAIL_OR_PASSWORD");
    }
    let older = server.get(&first).await;
    assert_eq!(
        older.header(header::LOCATION),
        Some("/?error=INVALID_TOKEN")
    );
    assert_eq!(older.cookies(), Vec::<&str>::new());
    chooses_a_password(&server, &newest).await;
}

/// T833: the same when somebody else signed up first and the owner of the mailbox second.
#[tokio::test]
async fn a_sign_up_before_the_owner_of_the_mailbox_keeps_no_password_either() {
    let server = server(true).await;
    server
        .sign_up_with("Somebody Else", "ana@example.test", OTHER_PASSWORD)
        .await;
    let theirs = server.opened_link().await;
    server.sign_up("Ana Lima", "ana@example.test").await;
    let newest = server.opened_link().await;
    let older = server.get(&theirs).await;
    assert_eq!(
        older.header(header::LOCATION),
        Some("/?error=INVALID_TOKEN")
    );
    chooses_a_password(&server, &newest).await;
}

/// Opens the newest link of an address that had two sign-ups: it signs in and leads to the page that sets a password,
/// with no mail. Neither password of the sign-ups works; the chosen one does, and the session stays.
async fn chooses_a_password(server: &Server, newest: &str) {
    let proved = server.get(newest).await;
    assert_eq!(proved.status, StatusCode::FOUND);
    let page = proved.header(header::LOCATION).expect("a page");
    let prefix = format!("{APP}/reset-password?token=");
    assert!(page.starts_with(&prefix), "{page}");
    let token = page.trim_start_matches(&prefix).to_owned();
    let session = proved.session();
    assert_eq!(server.who(&session).await.status, StatusCode::OK);
    for password in [PASSWORD, OTHER_PASSWORD] {
        let refused = server.sign_in("ana@example.test", password).await;
        assert_eq!(code(&refused), "INVALID_EMAIL_OR_PASSWORD");
    }
    let chosen = json!({"token": token, "newPassword": CHOSEN});
    let reset = "/api/auth/reset-password";
    let done = server.post_with(reset, chosen, &session).await;
    assert_eq!(
        (done.status, done.body.clone()),
        (StatusCode::OK, json!({"status": true}))
    );
    assert_eq!(server.mail.messages().await.len(), 2, "no mail to choose");
    let still = server.who(&session).await;
    assert_eq!(still.status, StatusCode::OK, "the same session");
    let ana = server.sign_in("ana@example.test", CHOSEN).await;
    assert_eq!(ana.status, StatusCode::OK);
    let theirs = server.sign_in("ana@example.test", OTHER_PASSWORD).await;
    assert_eq!(code(&theirs), "INVALID_EMAIL_OR_PASSWORD");
}

/// The recorded cases "signing in before the address is proven sends the mail again" to "a link of a proof one hour
/// later" of `identity/password.json`.
#[tokio::test]
async fn the_link_of_the_mail_proves_the_address_and_signs_in_once() {
    let server = server(true).await;
    server.sign_up("Ana Lima", "ana@example.test").await;
    let first = server.opened_link().await;
    let early = server.sign_in("ana@example.test", PASSWORD).await;
    assert_eq!(
        (early.status, code(&early)),
        (StatusCode::FORBIDDEN, "EMAIL_NOT_VERIFIED")
    );
    assert_eq!(server.mail.messages().await.len(), 2, "the mail went again");
    server.later(Duration::seconds(1));
    let proved = server.get(&first).await;
    assert_eq!(proved.status, StatusCode::FOUND);
    assert_eq!(proved.header(header::LOCATION), Some("/"));
    let cookie = "; Max-Age=28800; Path=/; HttpOnly; SameSite=Lax";
    assert!(proved.cookies()[0].ends_with(cookie));
    let who = server.who(&proved.session()).await;
    assert_eq!(who.status, StatusCode::OK);
    let id = who.body["userId"].as_str().expect("an id");
    assert_eq!(
        who.body,
        json!({"userId": id, "tenant": format!("user:{id}")})
    );
    let twice = server.get(&first).await;
    assert_eq!(
        (twice.status, twice.header(header::LOCATION)),
        (StatusCode::FOUND, Some("/"))
    );
    assert_eq!(twice.cookies(), Vec::<&str>::new());
    let no_token = server
        .get("/api/auth/verify-email?token=not-a-token&callbackURL=%2F")
        .await;
    assert_eq!(
        no_token.header(header::LOCATION),
        Some("/?error=INVALID_TOKEN")
    );
    server.sign_up("Late", "late@example.test").await;
    let late = server.opened_link().await;
    server.later(Duration::HOUR + Duration::SECOND);
    let expired = server.get(&late).await;
    assert_eq!(
        expired.header(header::LOCATION),
        Some("/?error=TOKEN_EXPIRED")
    );
}

/// The recorded cases "a wrong password" to "the session after sign-out" of `identity/password.json`, and the
/// composed and full-width letters of the same password.
#[tokio::test]
async fn a_password_signs_in_a_proven_address() {
    let server = server(true).await;
    server.proven("Ana Lima", "ana@example.test").await;
    let wrong = server.sign_in("ana@example.test", "not the password").await;
    assert_eq!(
        (wrong.status, code(&wrong), message(&wrong)),
        (
            StatusCode::UNAUTHORIZED,
            "INVALID_EMAIL_OR_PASSWORD",
            "Invalid email or password"
        )
    );
    let unknown = server.sign_in("unknown@example.test", PASSWORD).await;
    assert_eq!(code(&unknown), "INVALID_EMAIL_OR_PASSWORD");
    let long = server.sign_in("ana@example.test", &"p".repeat(129)).await;
    assert_eq!(code(&long), "PASSWORD_TOO_LONG");
    let capitals = server.sign_in("ANA@EXAMPLE.TEST", PASSWORD).await;
    assert_eq!(capitals.status, StatusCode::OK);
    assert_eq!(capitals.body["redirect"], false);
    assert_eq!(capitals.body["token"], capitals.session());
    let body = json!({"email": "ana@example.test", "password": PASSWORD, "rememberMe": false});
    let forgotten = server.post("/api/auth/sign-in/email", body).await;
    assert_eq!(forgotten.cookies().len(), 2);
    assert!(forgotten.cookies()[1].starts_with("pinler-id.dont_remember="));
    let body =
        json!({"email": "ana@example.test", "password": PASSWORD, "callbackURL": "/projects"});
    let going = server.post("/api/auth/sign-in/email", body).await;
    assert_eq!(
        (going.body["redirect"].clone(), going.body["url"].clone()),
        (json!(true), json!("/projects"))
    );
    assert_eq!(going.header(header::LOCATION), Some("/projects"));
    let session = going.session();
    let out = server
        .post_with(
            "/api/auth/sign-out",
            json!({"disableRedirect": true}),
            &session,
        )
        .await;
    assert_eq!(
        (out.status, out.body.clone()),
        (StatusCode::OK, json!({"success": true}))
    );
    assert_eq!(out.cookies().len(), 3);
    let gone = server.who(&session).await;
    assert_eq!(
        (gone.status, message(&gone)),
        (StatusCode::UNAUTHORIZED, "Sign in to your workspace.")
    );
    let again = server
        .post("/api/auth/sign-out", json!({"disableRedirect": true}))
        .await;
    assert_eq!(again.status, StatusCode::OK);
    let composed = "Cr\u{e8}me br\u{fb}l\u{e9}e is twelve";
    let body = json!({"name": "\u{dc}mit", "email": "composed@example.test", "password": composed, "callbackURL": "/"});
    server.post("/api/auth/sign-up/email", body).await;
    server.get(&server.opened_link().await).await;
    let decomposed = "Cre\u{300}me bru\u{302}le\u{301}e is twelve";
    assert_eq!(
        server
            .sign_in("composed@example.test", decomposed)
            .await
            .status,
        StatusCode::OK
    );
    let full_width = "\u{ff23}r\u{e8}me br\u{fb}l\u{e9}e is twelve";
    assert_eq!(
        server
            .sign_in("composed@example.test", full_width)
            .await
            .status,
        StatusCode::OK
    );
}

/// A browser may still hold the cookie of a session that ended elsewhere, and sends it with the next sign-in.
#[tokio::test]
async fn a_dead_session_the_browser_still_holds_does_not_cancel_the_next_sign_in() {
    let server = server(true).await;
    let revoked = server.proven("Ana Lima", "ana@example.test").await;
    let out = json!({"disableRedirect": true});
    server.post_with("/api/auth/sign-out", out, &revoked).await;
    let body = json!({"email": "ana@example.test", "password": PASSWORD});
    let again = server
        .post_with("/api/auth/sign-in/email", body, &revoked)
        .await;
    assert_eq!(again.status, StatusCode::OK, "{again:?}");
    let written = again.cookies();
    assert_eq!(written.len(), 1, "no cookie takes the new session away");
    let session = again.session();
    assert_ne!(session, revoked);
    assert_eq!(server.who(&session).await.status, StatusCode::OK);
    let dead = server.who(&revoked).await;
    assert_eq!(dead.status, StatusCode::UNAUTHORIZED);
}

/// The recorded cases of `identity/session-times.json`: 8 hours, or 24 without remember me, both at their end still.
#[tokio::test]
async fn a_session_lives_until_the_moment_of_its_end() {
    let server = server(true).await;
    server.proven("Sam Sessions", "sam@example.test").await;
    let remembered = server.sign_in("sam@example.test", PASSWORD).await.session();
    let body = json!({"email": "sam@example.test", "password": PASSWORD, "rememberMe": false});
    let forgotten = server.post("/api/auth/sign-in/email", body).await.session();
    server.later(Duration::hours(8));
    assert_eq!(server.who(&remembered).await.status, StatusCode::OK);
    server.later(Duration::SECOND);
    assert_eq!(
        server.who(&remembered).await.status,
        StatusCode::UNAUTHORIZED
    );
    server.later(Duration::hours(16) - Duration::SECOND);
    assert_eq!(server.who(&forgotten).await.status, StatusCode::OK);
    server.later(Duration::SECOND);
    assert_eq!(
        server.who(&forgotten).await.status,
        StatusCode::UNAUTHORIZED
    );
    let unknown = server.get("/v1/auth/session").await;
    assert_eq!(unknown.status, StatusCode::UNAUTHORIZED);
}

/// The recorded cases "a known address asks for a reset" to "the new password" of `identity/password.json`.
#[tokio::test]
async fn a_new_password_ends_every_session() {
    let server = server(true).await;
    server.proven("Ana Lima", "ana@example.test").await;
    let path = "/api/auth/request-password-reset";
    let asked = server
        .post(
            path,
            json!({"email": "ana@example.test", "redirectTo": "/reset-password"}),
        )
        .await;
    let said = json!({"status": true, "message": "If this email exists in our system, check your email for the reset link"});
    assert_eq!(asked.body, said);
    let link = server.mail.last_link().await;
    let token = link
        .split('/')
        .next_back()
        .expect("a token")
        .split('?')
        .next()
        .expect("a token")
        .to_owned();
    assert!(link.ends_with("?callbackURL=%2Freset-password"));
    let unknown = server
        .post(
            path,
            json!({"email": "unknown@example.test", "redirectTo": "/reset-password"}),
        )
        .await;
    assert_eq!(unknown.body, said);
    assert_eq!(
        server.mail.messages().await.len(),
        2,
        "one proof and one reset"
    );
    let form = server.get(&server.opened_link().await).await;
    let to_form = format!("{APP}/reset-password?token={token}");
    assert_eq!(
        (form.status, form.header(header::LOCATION)),
        (StatusCode::FOUND, Some(to_form.as_str()))
    );
    let nothing = server
        .get("/api/auth/reset-password/NoSuchToken0000000000?callbackURL=%2Freset-password")
        .await;
    let refused = format!("{APP}/reset-password?error=INVALID_TOKEN");
    assert_eq!(nothing.header(header::LOCATION), Some(refused.as_str()));
    for elsewhere in [
        "https%3A%2F%2Fevil.example.test%2F",
        "%2F%2Fevil.example.test",
    ] {
        let path = format!("/api/auth/reset-password/{token}?callbackURL={elsewhere}");
        let away = server.get(&path).await;
        assert_eq!(
            (away.status, message(&away), away.header(header::LOCATION)),
            (
                StatusCode::BAD_REQUEST,
                "Use a destination on this workspace.",
                None
            )
        );
    }
    let before = server.sign_in("ana@example.test", PASSWORD).await.session();
    let reset = "/api/auth/reset-password";
    let short = server
        .post(reset, json!({"token": token, "newPassword": "nnnnnnnnnnn"}))
        .await;
    assert_eq!(code(&short), "PASSWORD_TOO_SHORT");
    // The browser that sends it is signed in, and somebody may have a copy of its cookie.
    let body = json!({"token": token, "newPassword": "new password"});
    let done = server.post_with(reset, body, &before).await;
    assert_eq!(
        (done.status, done.body.clone()),
        (StatusCode::OK, json!({"status": true}))
    );
    let twice = server
        .post(
            reset,
            json!({"token": token, "newPassword": "newer password"}),
        )
        .await;
    assert_eq!(
        (code(&twice), message(&twice)),
        ("INVALID_TOKEN", "Invalid token")
    );
    assert_eq!(server.who(&before).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        server.sign_in("ana@example.test", PASSWORD).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        server
            .sign_in("ana@example.test", "new password")
            .await
            .status,
        StatusCode::OK
    );
}

/// The recorded cases of `identity/mail-link.json`.
#[tokio::test]
async fn a_link_in_a_mail_signs_in_once_for_ten_minutes() {
    let server = server(true).await;
    let path = "/api/auth/sign-in/magic-link";
    let no_address = server
        .post(path, json!({"email": "not-an-address", "callbackURL": "/"}))
        .await;
    assert_eq!(message(&no_address), "[body.email] Invalid email address");
    let asked = server
        .post(
            path,
            json!({"email": "Marie.Link@Example.TEST", "callbackURL": "/projects?tab=1"}),
        )
        .await;
    assert_eq!(asked.body, json!({"status": true}));
    let mail = server.mail.messages().await.pop().expect("a mail");
    assert_eq!(mail.to[0].as_str(), "Marie.Link@example.test");
    assert_eq!(mail.subject, "Sign in to Pinler");
    let link = server.opened_link().await;
    assert!(link.ends_with("&callbackURL=%2Fprojects%3Ftab%3D1"));
    let opened = server.get(&link).await;
    let target = format!("{APP}/projects?tab=1");
    assert_eq!(opened.header(header::LOCATION), Some(target.as_str()));
    let who = server.who(&opened.session()).await;
    assert_eq!(who.status, StatusCode::OK);
    let twice = server.get(&link).await;
    let refused = format!("{APP}/projects?tab=1&error=INVALID_TOKEN");
    assert_eq!(twice.header(header::LOCATION), Some(refused.as_str()));
    let no_token = server
        .get("/api/auth/magic-link/verify?callbackURL=%2F")
        .await;
    assert_eq!(
        message(&no_token),
        "[query.token] Invalid input: expected string, received undefined"
    );
    server
        .post(
            path,
            json!({"email": "marie.link@example.test", "callbackURL": "/"}),
        )
        .await;
    let at_the_end = server.opened_link().await;
    server.later(Duration::minutes(10));
    assert!(
        !server.get(&at_the_end).await.cookies().is_empty(),
        "at exactly ten minutes it opens"
    );
    server
        .post(
            path,
            json!({"email": "marie.link@example.test", "callbackURL": "/"}),
        )
        .await;
    let after = server.opened_link().await;
    server.later(Duration::minutes(10) + Duration::SECOND);
    let late = server.get(&after).await;
    let refused = format!("{APP}/?error=INVALID_TOKEN");
    assert_eq!(late.header(header::LOCATION), Some(refused.as_str()));
}

/// The recorded cases "someone registers an address with a password and never proves it" to "the password of the
/// other person is gone" of `identity/mail-link.json`.
#[tokio::test]
async fn the_owner_of_an_address_takes_it_back_with_a_link() {
    let server = server(true).await;
    let body = json!({"name": "Not The Owner", "email": "prepared@example.test", "password": "a password of someone else"});
    server.post("/api/auth/sign-up/email", body).await;
    let path = "/api/auth/sign-in/magic-link";
    server
        .post(
            path,
            json!({"email": "prepared@example.test", "callbackURL": "/"}),
        )
        .await;
    let opened = server.get(&server.opened_link().await).await;
    assert_eq!(server.who(&opened.session()).await.status, StatusCode::OK);
    let theirs = server
        .sign_in("prepared@example.test", "a password of someone else")
        .await;
    assert_eq!(code(&theirs), "INVALID_EMAIL_OR_PASSWORD");
}

/// The recorded cases of `identity/mail-down.json`: a sign-up and a reset answer as always, a link that signs in does
/// not, and a password needs no mail. The old server answered 500 without a word for the link; the new one says why.
#[tokio::test]
async fn a_mail_server_that_is_down_stops_only_the_link_that_signs_in() {
    let server = server(true).await;
    server.proven("Ready Down", "ready@example.test").await;
    server.mail.down.store(true, Ordering::SeqCst);
    assert_eq!(
        server.sign_up("Down", "down@example.test").await.status,
        StatusCode::OK
    );
    let reset = server
        .post(
            "/api/auth/request-password-reset",
            json!({"email": "ready@example.test"}),
        )
        .await;
    assert_eq!(reset.status, StatusCode::OK);
    let link = server
        .post(
            "/api/auth/sign-in/magic-link",
            json!({"email": "marie@example.test"}),
        )
        .await;
    assert_eq!(
        (link.status, message(&link)),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "The sign-in service is unavailable."
        )
    );
    assert_eq!(
        server.sign_in("ready@example.test", PASSWORD).await.status,
        StatusCode::OK
    );
}

/// The recorded cases of `identity/switched-off.json` and of `identity/no-mail.json` for the methods that are off.
#[tokio::test]
async fn where_nobody_signs_in_the_doors_say_so() {
    let server = server(false).await;
    let methods = server.get("/v1/auth/methods").await;
    let none = json!({"everId": false, "emailPassword": false, "magicLink": false, "social": []});
    assert_eq!(
        (methods.status, methods.body.clone()),
        (StatusCode::OK, none)
    );
    let error = server.get("/api/auth/error").await;
    assert_eq!(
        (error.status, message(&error)),
        (StatusCode::NOT_FOUND, "Account sign-in is unavailable.")
    );
    let sign_in = server.sign_in("off@example.test", PASSWORD).await;
    assert_eq!(sign_in.status, StatusCode::NOT_FOUND);
    let ways = server.get("/api/auth/list-accounts").await;
    assert_eq!(
        (ways.status, message(&ways)),
        (StatusCode::NOT_FOUND, "Account sign-in is unavailable.")
    );
}

/// The recorded cases "error goes to the start page with a mark" and "the methods" of `identity/surface.json`.
#[tokio::test]
async fn the_error_page_leads_to_the_start_with_a_mark() {
    let server = server(true).await;
    let error = server.get("/api/auth/error").await;
    let start = format!("{APP}/?authError=1");
    assert_eq!(
        (error.status, error.header(header::LOCATION)),
        (StatusCode::SEE_OTHER, Some(start.as_str()))
    );
    assert_eq!(
        error.header(header::CONTENT_TYPE),
        Some("text/plain; charset=utf-8")
    );
    let methods = server.get("/v1/auth/methods").await;
    let on = json!({"everId": false, "emailPassword": true, "magicLink": true, "social": []});
    assert_eq!(methods.body, on);
}

/// The links in mails name the address of sign-in, and the pages of the app may ask beside its own.
#[tokio::test]
async fn sign_in_may_have_an_address_of_its_own() {
    let own = "http://localhost:3000";
    let server = server_with(true, &[("PINLER_AUTH_URL", own)]).await;
    let joined = server.sign_up("Ana Lima", "ana@example.test").await;
    assert_eq!(joined.status, StatusCode::OK, "{joined:?}");
    let link = server.mail.last_link().await;
    assert!(
        link.starts_with("http://localhost:3000/api/auth/"),
        "{link}"
    );
    for (page, status) in [
        (own, StatusCode::OK),
        ("http://localhost:3001", StatusCode::FORBIDDEN),
    ] {
        let path = "/api/auth/request-password-reset";
        let body = json!({"email": "ana@example.test", "redirectTo": "/reset-password"});
        let asked = server
            .send(Method::POST, path, Some(body), &[("origin", page)])
            .await;
        assert_eq!(asked.status, status, "{page}");
    }
}

/// The recorded order of `identity/surface.json`: the origin, the body, the return address, then the limit of the
/// network, which counts refused requests too.
#[tokio::test]
async fn the_surface_checks_in_its_order() {
    let server = server(true).await;
    let path = "/api/auth/sign-in/email";
    let foreign = [("origin", "https://other.example.test")];
    let body = json!({"email": "a@example.test", "password": PASSWORD});
    let from_elsewhere = server.send(Method::POST, path, Some(body), &foreign).await;
    assert_eq!(
        (from_elsewhere.status, message(&from_elsewhere)),
        (StatusCode::FORBIDDEN, "Invalid sign-in origin.")
    );
    let unknown_member = server
        .post(
            path,
            json!({"email": "a@example.test", "password": PASSWORD, "extra": 1}),
        )
        .await;
    assert_eq!(
        (unknown_member.status, message(&unknown_member)),
        (StatusCode::BAD_REQUEST, "Invalid sign-in request.")
    );
    let body = json!({"email": "a@example.test", "password": PASSWORD, "callbackURL": "https://other.example.test/"});
    let elsewhere = server.post(path, body).await;
    assert_eq!(message(&elsewhere), "Use a destination on this workspace.");
    let network = IpAddr::V4(Ipv4Addr::new(198, 18, 9, 9));
    let body = || Some(json!({"email": "a@example.test", "password": PASSWORD}));
    for _ in 0..3 {
        let let_through = server
            .send_from(network, Method::POST, path, body(), &[])
            .await;
        assert_eq!(let_through.status, StatusCode::UNAUTHORIZED);
    }
    let waits = server
        .send_from(network, Method::POST, path, body(), &[])
        .await;
    assert_eq!(
        (waits.status, message(&waits)),
        (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests. Please try again later."
        )
    );
    assert_eq!(waits.header(header::RETRY_AFTER), Some("10"));
}

/// The recorded cases "a password person signs in again" to "after 15 minutes removing is refused" of
/// `identity/providers.json`, for a person with a password: it is listed, never taken away here, and the ways in change
/// only within a quarter of an hour of signing in.
#[tokio::test]
async fn a_password_is_listed_but_never_taken_away_here() {
    let server = server(true).await;
    let session = server
        .proven("Pia Password", "pia.password@example.test")
        .await;
    let ways = server.ways_in(&session).await;
    assert_eq!(ways.status, StatusCode::OK, "{ways:?}");
    let id = ways.body[0]["id"].as_str().expect("an id").to_owned();
    let listed = json!([{"id": id, "providerId": "credential", "canDisconnect": false}]);
    assert_eq!(ways.body, listed);
    let unlink = "/api/auth/unlink-account";
    let kept = server
        .post_with(unlink, json!({"accountId": id}), &session)
        .await;
    assert_eq!(
        (kept.status, message(&kept)),
        (
            StatusCode::BAD_REQUEST,
            "Use password recovery to manage your password."
        )
    );
    let unnamed = [json!({}), json!({"accountId": "m".repeat(129)})];
    for body in unnamed {
        let refused = server.post_with(unlink, body, &session).await;
        assert_eq!(
            (refused.status, message(&refused)),
            (
                StatusCode::BAD_REQUEST,
                "Supply a sign-in method identifier."
            )
        );
    }
    let nobody = json!({"accountId": "no-such-method"});
    let unknown = server.post_with(unlink, nobody, &session).await;
    assert_eq!(
        (unknown.status, message(&unknown)),
        (StatusCode::NOT_FOUND, "This sign-in method was not found.")
    );
    let stranger = server.get("/api/auth/list-accounts").await;
    assert_eq!(
        (stranger.status, message(&stranger)),
        (
            StatusCode::UNAUTHORIZED,
            "Sign in with your verified account."
        )
    );
    server.later(Duration::minutes(15));
    let still = server.ways_in(&session).await;
    assert_eq!(still.body, listed);
    let late = server
        .post_with(unlink, json!({"accountId": id}), &session)
        .await;
    assert_eq!(
        (late.status, code(&late), message(&late)),
        (
            StatusCode::FORBIDDEN,
            "SESSION_NOT_FRESH",
            "Sign in again to change your account settings."
        )
    );
}

/// Taking a way in away is a change of an account, which the rate windows of signing in do not count, and which a
/// page of another site cannot ask for.
#[tokio::test]
async fn the_ways_in_are_not_counted_but_kept_to_the_app() {
    let server = server(true).await;
    let session = server.proven("Ola Often", "ola.often@example.test").await;
    let network = IpAddr::V4(Ipv4Addr::new(198, 18, 2, 1));
    let cookie = format!("pinler-id.session_token={session}");
    let body = json!({"accountId": "no-such-method"});
    for _ in 0..5 {
        let headers = [("cookie", cookie.as_str())];
        let path = "/api/auth/unlink-account";
        let answer = server
            .send_from(network, Method::POST, path, Some(body.clone()), &headers)
            .await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
    let foreign = [
        ("cookie", cookie.as_str()),
        ("origin", "https://other.example.test"),
    ];
    let refused = server
        .send(
            Method::POST,
            "/api/auth/unlink-account",
            Some(body),
            &foreign,
        )
        .await;
    assert_eq!(
        (refused.status, message(&refused)),
        (StatusCode::FORBIDDEN, "Invalid sign-in origin.")
    );
}

/// The middle of a list of times.
fn median(mut times: Vec<std::time::Duration>) -> std::time::Duration {
    times.sort();
    times[times.len() / 2]
}

/// An address with an account and one without take the same work: a sign-up hashes the password either way, and a
/// request for a new password writes its link either way. Mails go after the answer. The bounds only catch work left
/// out on one side, which would make it many times faster; the times are printed for the pull request.
#[tokio::test]
async fn known_and_unknown_addresses_take_the_same_time() {
    let server = server(true).await;
    server.proven("Kim Known", "kim@example.test").await;
    server.sign_up("Una Unproven", "una@example.test").await;
    let tries = 15;
    let mut known = Vec::new();
    let mut unproven = Vec::new();
    let mut unknown = Vec::new();
    for count in 0..tries {
        let at = Instant::now();
        let again = server.sign_up("Kim Again", "kim@example.test").await;
        known.push(at.elapsed());
        let at = Instant::now();
        let before_proof = server.sign_up("Una Again", "una@example.test").await;
        unproven.push(at.elapsed());
        let at = Instant::now();
        let address = format!("new{count}@example.test");
        let new = server.sign_up("Nia New", &address).await;
        unknown.push(at.elapsed());
        let statuses = [again.status, before_proof.status, new.status];
        assert_eq!(statuses, [StatusCode::OK; 3]);
    }
    let (known, unproven, unknown) = (median(known), median(unproven), median(unknown));
    eprintln!(
        "sign-up, median of {tries}: known address {known:?}, not proven {unproven:?}, new address {unknown:?}"
    );
    for one in [known, unproven] {
        assert!(
            one * 2 > unknown && unknown * 2 > one,
            "{one:?} {unknown:?}"
        );
    }
    let path = "/api/auth/request-password-reset";
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    for count in 0..tries {
        let at = Instant::now();
        let asked = server
            .post(path, json!({"email": "kim@example.test"}))
            .await;
        known.push(at.elapsed());
        let at = Instant::now();
        let address = format!("nobody{count}@example.test");
        let nobody = server.post(path, json!({"email": address})).await;
        unknown.push(at.elapsed());
        assert_eq!(
            (asked.status, asked.body.clone()),
            (nobody.status, nobody.body)
        );
        assert_eq!(asked.status, StatusCode::OK);
    }
    let (known, unknown) = (median(known), median(unknown));
    eprintln!(
        "reset request, median of {tries}: known address {known:?}, unknown address {unknown:?}"
    );
    assert!(
        known < unknown * 3 && unknown < known * 3,
        "{known:?} {unknown:?}"
    );
}

/// 48 sign-ins at once, each with its hash, while the page of the ways in is read: the hashes run beside the threads
/// that answer, as many at once as there are cores, so the reads do not wait for them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sign_ins_under_load_do_not_hold_up_other_requests() {
    let server = server(true).await;
    let at = Instant::now();
    let sign_ins = (0..48).map(|count| {
        let address = format!("load{count}@example.test");
        let server = &server;
        async move { server.sign_in(&address, "a wrong password").await.status }
    });
    let reads = (0..10).map(|count| {
        let server = &server;
        async move {
            tokio::time::sleep(std::time::Duration::from_millis(count * 25)).await;
            let at = Instant::now();
            let answer = server.get("/v1/auth/methods").await;
            (answer.status, at.elapsed())
        }
    });
    let (signed, read) = tokio::join!(join_all(sign_ins), join_all(reads));
    let all = at.elapsed();
    assert!(
        signed
            .iter()
            .all(|status| *status == StatusCode::UNAUTHORIZED)
    );
    assert!(read.iter().all(|(status, _)| *status == StatusCode::OK));
    let slowest = read.iter().map(|(_, took)| *took).max().unwrap_or_default();
    eprintln!("48 sign-ins in {all:?}; the slowest of 10 reads meanwhile took {slowest:?}");
    assert!(
        slowest < std::time::Duration::from_millis(500),
        "{slowest:?}"
    );
}

/// How many of these answers opened a session.
fn sessions_opened(answers: &[Answered]) -> usize {
    let opened = answers.iter().filter(|answer| {
        let cookies = answer.cookies();
        cookies.iter().any(|cookie| {
            cookie.starts_with("pinler-id.session_token=") && !cookie.contains("Max-Age=0")
        })
    });
    opened.count()
}

/// The plan of 025, "one transaction each": a link works once, also when it is opened twice at the same moment, as a
/// mail program that checks links does. Both clicks go on to the app; one of them with a session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_link_opened_twice_at_once_opens_one_session() {
    let server = server(true).await;
    server
        .sign_up("Twice Proven", "twice.proven@example.test")
        .await;
    let proof = server.opened_link().await;
    let clicks = join_all([server.get(&proof), server.get(&proof)]).await;
    assert!(clicks.iter().all(|click| click.status == StatusCode::FOUND));
    assert!(
        clicks
            .iter()
            .all(|click| click.header(header::LOCATION) == Some("/"))
    );
    assert_eq!(sessions_opened(&clicks), 1, "{clicks:?}");
    let asked = json!({"email": "twice.link@example.test", "callbackURL": "/projects"});
    let sent = server.post("/api/auth/sign-in/magic-link", asked).await;
    assert_eq!(sent.status, StatusCode::OK);
    let link = server.opened_link().await;
    let clicks = join_all([server.get(&link), server.get(&link)]).await;
    assert_eq!(sessions_opened(&clicks), 1, "{clicks:?}");
    let locations: Vec<_> = clicks
        .iter()
        .filter_map(|click| click.header(header::LOCATION))
        .collect();
    assert!(
        locations.contains(&"http://localhost:4311/projects"),
        "{locations:?}"
    );
    assert!(
        locations.contains(&"http://localhost:4311/projects?error=INVALID_TOKEN"),
        "{locations:?}"
    );
}

/// Links to a new password count in one window of their route, whatever their token, so made-up tokens neither get
/// a window each nor fill the table.
#[tokio::test]
async fn made_up_reset_links_share_one_window() {
    let server = server(true).await;
    let network = IpAddr::V4(Ipv4Addr::new(198, 18, 2, 1));
    for count in 0..100 {
        let path = format!("/api/auth/reset-password/made-up-{count}");
        let opened = server
            .send_from(network, Method::GET, &path, None, &[])
            .await;
        assert_eq!(opened.status, StatusCode::FOUND, "{count}: {opened:?}");
    }
    let path = "/api/auth/reset-password/one-more";
    let refused = server
        .send_from(network, Method::GET, path, None, &[])
        .await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
}

/// The recorded cases of `start/quotas-and-hand-over.json` from "the visitor asks for a mail link in the same browser" to
/// "the visitor's session is gone": the work of the visitor moves into the workspace of the account, and the visitor
/// ends.
#[tokio::test]
async fn a_visitor_who_opens_a_mail_link_keeps_the_work() {
    let server = server(true).await;
    let visitor = server.visitor().await;
    let asked = json!({"email": "vic.visitor@example.test", "callbackURL": "/projects"});
    let path = "/api/auth/sign-in/magic-link";
    let sent = server
        .with_cookie(Method::POST, path, Some(asked), &visitor)
        .await;
    assert_eq!(sent.status, StatusCode::OK);
    let link = server.opened_link().await;
    let opened = server.with_cookie(Method::GET, &link, None, &visitor).await;
    assert_eq!(opened.status, StatusCode::FOUND, "{opened:?}");
    let account = opened.session();
    let who = server.who(&account).await;
    let id = who.body["userId"].as_str().expect("an id");
    assert_eq!(
        who.body,
        json!({"userId": id, "tenant": format!("user:{id}")})
    );
    let moves = server.moves();
    assert!(
        matches!(moves.as_slice(), [(from, to)] if from != to),
        "{moves:?}"
    );
    let gone = server.who(&visitor).await;
    assert_eq!(gone.status, StatusCode::UNAUTHORIZED);
    let again = json!({"challenge": "x", "proof": "y"});
    let path = "/api/auth/anonymous";
    let existing = server
        .with_cookie(Method::POST, path, Some(again), &account)
        .await;
    assert_eq!(
        (existing.status, existing.body),
        (StatusCode::CREATED, json!({"status": "existing"}))
    );
}

/// The plan of 025: a password that signs in, and the link that proves the address of a sign-up, hand the work of the
/// visitor in the same browser over too; the session of an account hands nothing over.
#[tokio::test]
async fn a_visitor_who_signs_in_or_proves_an_address_keeps_the_work() {
    let server = server(true).await;
    let account = server.proven("Pia Proven", "pia.proven@example.test").await;
    let visitor = server.visitor().await;
    let body = json!({"email": "pia.proven@example.test", "password": PASSWORD});
    let path = "/api/auth/sign-in/email";
    let signed = server
        .with_cookie(Method::POST, path, Some(body.clone()), &visitor)
        .await;
    assert_eq!(signed.status, StatusCode::OK, "{signed:?}");
    assert_eq!(server.moves().len(), 1);
    assert_eq!(server.who(&visitor).await.status, StatusCode::UNAUTHORIZED);
    let again = server
        .with_cookie(Method::POST, path, Some(body), &account)
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(server.moves().len(), 1, "an account hands nothing over");
    let visitor = server.visitor().await;
    let joined = json!({"name": "Sam Signup", "email": "sam@example.test", "password": PASSWORD, "callbackURL": "/"});
    let path = "/api/auth/sign-up/email";
    let signed_up = server
        .with_cookie(Method::POST, path, Some(joined), &visitor)
        .await;
    assert_eq!(signed_up.status, StatusCode::OK);
    assert_eq!(server.moves().len(), 1, "a sign-up opens no session");
    let proof = server.opened_link().await;
    let proved = server
        .with_cookie(Method::GET, &proof, None, &visitor)
        .await;
    assert_eq!(proved.status, StatusCode::FOUND, "{proved:?}");
    assert_eq!(server.moves().len(), 2);
    assert_eq!(server.who(&visitor).await.status, StatusCode::UNAUTHORIZED);
}
