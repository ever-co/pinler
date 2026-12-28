// SPDX-License-Identifier: Apache-2.0
//! What leaves a running server of this build for a person or for another site: the letters of signing in, and an alert
//! by mail and by signed webhook. A mail server and a site of the test itself take them. And what a server without mail
//! says instead of keeping silent.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

#[path = "../../../server/tests/common/mod.rs"]
mod common;
mod log;
mod mail_box;
mod server;
mod site;
mod workspaces;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_api::compose;
use ever_pinler_plugin_research_fake::ResearchFake;
use serde_json::{Value, json};

use crate::log::Log;
use crate::mail_box::MailBox;
use crate::server::{APP, Browser, Server};
use crate::site::Site;

const PASSWORD: &str = "twelve chars";
const NEW_PASSWORD: &str = "another twelve chars";
const AUTH_SECRET: (&str, &str) = (
    "PINLER_AUTH_SECRET",
    "made-up-sign-in-secret-of-the-letter-tests",
);
const SENDER: (&str, &str) = ("PINLER_AUTH_EMAIL_FROM", "Pinler <pinler@example.test>");
const KEY: &str = "made-up-operator-key-of-the-letter-tests";
const EMAIL_CHANNEL: &str = "@ever-pinler/alert-sink-email";

/// Waits for something the server does by itself.
async fn until(what: &str, is_so: impl AsyncFn() -> bool) {
    let mut looks = 0;
    while !is_so().await {
        looks += 1;
        assert!(looks < 600, "not within 30 seconds: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn operator_keys() -> String {
    json!({ "acme": KEY }).to_string()
}

fn message(body: &Value) -> &str {
    body["message"].as_str().expect("a sentence")
}

/// Signs up and opens the link of the letter with this number.
async fn joins(browser: &mut Browser<'_>, mails: &MailBox, number: usize, name: &str) {
    let address = format!("{name}@example.test");
    let body = json!({ "name": name, "email": address, "password": PASSWORD, "callbackURL": "/" });
    let (status, joined) = browser.post("/api/auth/sign-up/email", &body).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert!(
        !browser.holds_a_session(),
        "not before the address is proven"
    );
    let letter = mails.letter(number).await;
    assert_eq!(letter.from, "pinler@example.test");
    assert_eq!(letter.to, [address]);
    assert_eq!(letter.subject, "Verify your Pinler email address");
    browser.opens(&letter.link()).await;
    assert!(browser.holds_a_session(), "the link signs in");
}

#[tokio::test]
async fn the_letters_of_signing_in_reach_the_mail_server_of_the_operator() {
    let mails = MailBox::open().await;
    let address = mails.address();
    let mail_server = ("PINLER_AUTH_SMTP_URL", address.as_str());
    let server = Server::start(&compose(), &[AUTH_SECRET, mail_server, SENDER]).await;
    let mut ana = server.browser();
    let (_, methods) = ana.get("/api/v1/auth/methods").await;
    let by_mail = (&methods["emailPassword"], &methods["magicLink"]);
    assert_eq!(by_mail, (&json!(true), &json!(true)), "{methods}");
    joins(&mut ana, &mails, 1, "ana").await;
    let (status, listed) = ana.get("/api/v1/workspaces").await;
    assert_eq!(status, StatusCode::OK, "{listed}");

    let mut elsewhere = server.browser();
    let asked = json!({ "email": "ana@example.test", "callbackURL": "/projects" });
    let path = "/api/auth/sign-in/magic-link";
    let (status, _) = elsewhere.post(path, &asked).await;
    assert_eq!(status, StatusCode::OK);
    let letter = mails.letter(2).await;
    assert_eq!(letter.subject, "Sign in to Pinler");
    let place = elsewhere.opens(&letter.link()).await;
    assert_eq!(place.as_str(), format!("{APP}/projects"));
    assert!(elsewhere.holds_a_session());
    let mut thief = server.browser();
    thief.opens(&letter.link()).await;
    assert!(!thief.holds_a_session(), "the link works once");

    let asked = json!({ "email": "ana@example.test", "redirectTo": "/reset-password" });
    let path = "/api/auth/request-password-reset";
    let (status, _) = thief.post(path, &asked).await;
    assert_eq!(status, StatusCode::OK);
    let letter = mails.letter(3).await;
    assert_eq!(letter.subject, "Reset your Pinler password");
    let page = elsewhere.opens(&letter.link()).await;
    assert_eq!(page.path(), "/reset-password");
    let (_, token) = page.query_pairs().next().expect("the token");
    let chosen = json!({ "token": token, "newPassword": NEW_PASSWORD });
    let (status, _) = elsewhere.post("/api/auth/reset-password", &chosen).await;
    assert_eq!(status, StatusCode::OK);
    let status_with = async |password: &str| {
        let body = json!({ "email": "ana@example.test", "password": password });
        thief.post("/api/auth/sign-in/email", &body).await.0
    };
    assert_eq!(status_with(PASSWORD).await, StatusCode::UNAUTHORIZED);
    assert_eq!(status_with(NEW_PASSWORD).await, StatusCode::OK);

    let unknown = json!({ "email": "nobody@example.test", "redirectTo": "/reset-password" });
    let (status, _) = thief.post(path, &unknown).await;
    assert_eq!(status, StatusCode::OK, "the answer tells nobody apart");
    assert_eq!(mails.letters().len(), 3, "no letter to an unknown address");
    server.stop().await;
}

/// An invitation is a link its maker hands on. No letter leaves for it.
#[tokio::test]
async fn a_second_person_joins_with_a_link_that_was_never_mailed() {
    let mails = MailBox::open().await;
    let address = mails.address();
    let mail_server = ("PINLER_AUTH_SMTP_URL", address.as_str());
    let server = Server::start(&compose(), &[AUTH_SECRET, mail_server, SENDER]).await;
    let (mut ana, mut ben) = (server.browser(), server.browser());
    joins(&mut ana, &mails, 1, "ana").await;
    let invitations = "/api/v1/workspace/invitations";
    let (status, invited) = ana.post(invitations, &json!({ "role": "editor" })).await;
    assert_eq!(status, StatusCode::CREATED, "{invited}");
    let link = json!({ "token": invited["token"] });

    joins(&mut ben, &mails, 2, "ben").await;
    let accept = "/api/v1/invitations/accept";
    let (status, joined) = ben.post(accept, &link).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (_, members) = ana.get("/api/v1/workspace/members").await;
    let members = members.as_array().expect("a list").iter();
    let members: Vec<_> = members.map(|one| &one["email"]).collect();
    assert_eq!(members, ["ana@example.test", "ben@example.test"]);

    let mut eve = server.browser();
    joins(&mut eve, &mails, 3, "eve").await;
    let (status, refused) = eve.post(accept, &link).await;
    assert!(status.is_client_error(), "the link works once: {refused}");
    let letters = mails.letters().into_iter();
    let subjects: Vec<String> = letters.map(|letter| letter.subject).collect();
    assert_eq!(subjects, ["Verify your Pinler email address"; 3]);
    server.stop().await;
}

#[tokio::test]
async fn an_alert_reaches_a_mailbox_and_a_site_that_checks_its_signature() {
    let (mails, site) = (MailBox::open().await, Site::open().await);
    let secret = STANDARD.encode("made-up-key-of-the-letter-tests-");
    let secret = format!("whsec_{secret}");
    let keys = operator_keys();
    let channels = format!("{EMAIL_CHANNEL},@ever-pinler/alert-sink-webhook");
    let (mail_server, webhook) = (mails.address(), site.address());
    let settings = [
        ("PINLER_API_KEYS", keys.as_str()),
        ("PINLER_ALERT_SINK_MODULES", channels.as_str()),
        (
            "PINLER_ALERT_SINK_GRANTS",
            r#"{"acme":["email","webhook"]}"#,
        ),
        ("PINLER_ALERT_EMAIL_SMTP_URL", mail_server.as_str()),
        ("PINLER_ALERT_EMAIL_FROM", "Pinler <alerts@example.test>"),
        ("PINLER_ALERT_EMAIL_TO", "team@example.test"),
        ("PINLER_ALERT_WEBHOOK_URL", webhook.as_str()),
        ("PINLER_ALERT_WEBHOOK_SECRET", secret.as_str()),
        ("PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS", "true"),
    ];
    let supplier = ResearchFake::built_in("video-sample").expect("a made-up supplier");
    let server = Server::start(&compose().plugin(supplier), &settings).await;
    let post = async |path: &str, body: Value| {
        let (status, answer) = server.with_key(KEY, (Method::POST, path), &body).await;
        assert!(status.is_success(), "{path}: {status} {answer}");
        answer
    };
    let product = json!({ "name": "Slotwise", "domain": "example.com" });
    let project = post("/v1/projects", product).await;
    let project = project["id"].as_str().expect("an id");
    let path = format!("/v1/projects/{project}/alert-rules");
    for channel in ["email", "webhook"] {
        post(&path, json!({ "trigger": "run-failed", "sinkId": channel })).await;
    }
    let path = format!("/v1/projects/{project}/runs");
    let no_video = json!({ "providerId": "video-sample", "capability": "transcript", "input": { "video": "no address" } });
    let run = post(&path, no_video).await;
    let run = run["id"].as_str().expect("an id");

    let letter = mails.letter(1).await;
    assert_eq!(letter.from, "alerts@example.test");
    assert_eq!(letter.to, ["team@example.test"]);
    assert_eq!(letter.subject, "Pinler alert: A research check failed");
    let line = format!("Open the run: {APP}/projects/{project}/runs/{run}");
    assert!(letter.text.contains(&line), "{}", letter.text);

    let delivered = site.first().await;
    assert!(
        delivered.is_signed_with(&secret),
        "the signature checks out"
    );
    let other = STANDARD.encode("another-key-of-the-letter-tests-");
    assert!(!delivered.is_signed_with(&format!("whsec_{other}")));
    assert_eq!(delivered.header("pinler-event"), "research.alert");
    assert!(delivered.body.contains(run), "{}", delivered.body);
    server.stop().await;
    assert_eq!((mails.letters().len(), site.delivered().len()), (1, 1));
}

#[tokio::test]
async fn a_server_without_mail_says_so_wherever_it_needs_a_letter() {
    let keys = operator_keys();
    let settings = [
        AUTH_SECRET,
        ("PINLER_AUTH_GITHUB_CLIENT_ID", "made-up"),
        ("PINLER_AUTH_GITHUB_CLIENT_SECRET", "made-up-client-secret"),
    ];
    let server = Server::start(&compose(), &settings).await;
    let browser = server.browser();
    let (_, methods) = browser.get("/api/v1/auth/methods").await;
    let others = json!({ "everId": false, "emailPassword": false, "magicLink": false, "social": ["github"] });
    assert_eq!(
        methods, others,
        "the page offers no way that needs a letter"
    );
    let calls = [
        (
            "/api/auth/sign-up/email",
            json!({ "name": "ana", "email": "ana@example.test", "password": PASSWORD }),
            "Email and password sign up is not enabled",
        ),
        (
            "/api/auth/request-password-reset",
            json!({ "email": "ana@example.test" }),
            "Email and password is not enabled",
        ),
        (
            "/api/auth/sign-in/magic-link",
            json!({ "email": "ana@example.test" }),
            "Signing in with a link by mail is not enabled",
        ),
    ];
    for (path, asked, sentence) in calls {
        let (status, refused) = browser.post(path, &asked).await;
        assert!(status.is_client_error(), "{path}: {status}");
        assert_eq!(message(&refused), sentence, "{path}");
    }
    server.stop().await;

    let listed = [
        ("PINLER_API_KEYS", keys.as_str()),
        ("PINLER_ALERT_SINK_MODULES", EMAIL_CHANNEL),
        ("PINLER_ALERT_EMAIL_TO", "team@example.test"),
    ];
    let refused = Server::try_start(&compose(), &listed).await.err();
    let refused = refused.expect("a channel that cannot deliver").to_string();
    let sentence = "alerts: Set PINLER_ALERT_EMAIL_SMTP_URL and PINLER_ALERT_EMAIL_FROM, or the sign-in mail settings, to email research alerts.";
    assert!(refused.contains(sentence), "{refused}");
}

/// Asks for a link by mail on a server that cannot send one. The answer is the same for an address with an account, so
/// it tells nobody who has one.
async fn mails_no_link(server: &Server) {
    let asked = json!({ "email": "ana@example.test", "callbackURL": "/" });
    let browser = server.browser();
    let (status, refused) = browser.post("/api/auth/sign-in/magic-link", &asked).await;
    let said = (status, message(&refused));
    let expected = "The sign-in service is unavailable.";
    assert_eq!(said, (StatusCode::SERVICE_UNAVAILABLE, expected));
}

#[tokio::test]
async fn a_link_that_cannot_be_mailed_is_refused_with_a_sentence() {
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await;
    let port = closed.expect("a port").local_addr().expect("one").port();
    let address = format!("smtp://127.0.0.1:{port}");
    let mail_server = ("PINLER_AUTH_SMTP_URL", address.as_str());
    let server = Server::start(&compose(), &[AUTH_SECRET, mail_server, SENDER]).await;
    mails_no_link(&server).await;
    server.stop().await;
}

/// The operator names the authority of the company and leaves the check of the certificate on.
#[tokio::test]
async fn a_mail_server_with_a_certificate_of_the_company_is_believed_once_the_operator_says_so() {
    let (mails, authority) = MailBox::open_private().await;
    let address = mails.address();
    let mail_server = ("PINLER_AUTH_SMTP_URL", address.as_str());
    let server = Server::start(&compose(), &[AUTH_SECRET, mail_server, SENDER]).await;
    mails_no_link(&server).await;
    server.stop().await;
    assert_eq!(mails.letters().len(), 0);

    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("company.pem");
    std::fs::write(&file, authority).expect("a file");
    let company = ("PINLER_EXTRA_CA_CERTS", file.to_str().expect("a path"));
    let settings = [AUTH_SECRET, mail_server, SENDER, company];
    let server = Server::start(&compose(), &settings).await;
    let mut ana = server.browser();
    joins(&mut ana, &mails, 1, "ana").await;
    server.stop().await;
}

#[tokio::test]
async fn the_log_warns_once_of_a_mail_server_whose_certificate_nobody_checks() {
    let log = Log::default();
    let _listening = log.listen();
    let address = "smtp://made-up-user:secret-word@mail.example.test";
    let started = async |address: &str| {
        let mail_server = ("PINLER_AUTH_SMTP_URL", address);
        let server = Server::start(&compose(), &[AUTH_SECRET, mail_server, SENDER]).await;
        server.stop().await;
        let said = log.text();
        let warnings = said.lines().filter(|line| line.contains("certificate"));
        warnings.map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(started(address).await, Vec::<String>::new());
    let unchecked = format!("{address}?tls.rejectUnauthorized=false");
    let warnings = started(&unchecked).await;
    let [warning] = warnings.as_slice() else {
        panic!("one warning: {warnings:?}");
    };
    for needed in ["WARN", "PINLER_AUTH_SMTP_URL", "PINLER_EXTRA_CA_CERTS"] {
        assert!(warning.contains(needed), "{needed}: {warning}");
    }
    for secret in ["made-up-user", "secret-word", "mail.example.test"] {
        assert!(!log.text().contains(secret), "{secret}: {}", log.text());
    }
}
