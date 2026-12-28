// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a mail provider against a mail server on 127.0.0.1, and talks to it as the old mail
//! library did.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod support;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Call, Contract, Failure, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_mail_api::failure::codes;
use ever_pinler_mail_api::testing::conformance::{self, Arrived, Bench, ServerAnswer};
use ever_pinler_mail_api::{Address, Mail, Message, Rendered, SenderName, details_of};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_mail_smtp::MailSmtp;
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use mail_parser::MessageParser;
use rcgen::{CertificateParams, date_time_ymd};
use serde_json::json;
use support::{Authority, Next, Offer, TestServer};

const AUTH_URL: &str = "PINLER_AUTH_SMTP_URL";
const AUTH_FROM: &str = "PINLER_AUTH_EMAIL_FROM";
const ALERT_URL: &str = "PINLER_ALERT_EMAIL_SMTP_URL";
const ALERT_FROM: &str = "PINLER_ALERT_EMAIL_FROM";

/// The plugin's provider with these variables, as the host builds it.
fn provider(values: &[(&str, String)]) -> (HostHandle, Arc<dyn Mail>) {
    provider_trusting(values, Vec::new())
}

/// The same, for an operator who trusts these certificates beside the public ones.
fn provider_trusting(
    values: &[(&str, String)],
    certificates: Vec<Vec<u8>>,
) -> (HostHandle, Arc<dyn Mail>) {
    let pairs = values
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()));
    let env = Env::from_source(pairs.collect::<HashMap<String, String>>());
    let manifest = MailSmtp.manifest();
    let declared = env.declared(&manifest.env).expect("declared");
    let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(declared)
        .certificates(certificates)
        .build();
    let mut registrar = Registrar::default();
    MailSmtp.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let built = (registration.factory)(host.clone()).expect("a provider");
    (host, built.get::<dyn Mail>().expect("mail"))
}

struct SmtpBench {
    server: TestServer,
    mail: Arc<dyn Mail>,
}

impl SmtpBench {
    async fn start() -> Self {
        let server = TestServer::start(Offer::Clear).await;
        let url = format!("smtp://made-up-user:secret-word@127.0.0.1:{}", server.port);
        let (_, mail) = provider(&[
            (AUTH_URL, url.clone()),
            (AUTH_FROM, "Pinler <mail@example.com>".to_owned()),
            (ALERT_URL, url),
            (ALERT_FROM, "Pinler alerts <alerts@example.com>".to_owned()),
        ]);
        Self { server, mail }
    }
}

#[async_trait]
impl Bench for SmtpBench {
    fn mail(&self) -> Arc<dyn Mail> {
        Arc::clone(&self.mail)
    }

    fn answer_next(&self, answer: ServerAnswer) {
        let next = match answer {
            ServerAnswer::Accept => return,
            ServerAnswer::Busy => Next::Busy,
            ServerAnswer::Refuse => Next::Refuse,
            ServerAnswer::RefuseRecipient(to) => Next::RefuseRecipient(to),
            ServerAnswer::RefuseLogin => Next::RefuseLogin,
            ServerAnswer::LoseAnswer => Next::LoseAnswer,
        };
        self.server.next(next);
    }

    async fn arrived(&self) -> Vec<Arrived> {
        self.server.received().iter().map(read).collect()
    }
}

/// A message as the server got it, read back by a parser of its own.
fn read(received: &support::Received) -> Arrived {
    let parsed = MessageParser::default()
        .parse(&received.data)
        .expect("a message");
    let headers = parsed.headers().iter().map(|header| {
        let name = header.raw_name().to_owned();
        let value = match name.to_ascii_lowercase().as_str() {
            "subject" => parsed.subject().unwrap_or_default().to_owned(),
            "message-id" => format!("<{}>", parsed.message_id().unwrap_or_default()),
            "to" => {
                let to = parsed
                    .to()
                    .into_iter()
                    .flat_map(|to| to.mailboxes().collect::<Vec<_>>());
                let addresses = to.filter_map(|to| to.address()).collect::<Vec<_>>();
                addresses.join(", ")
            }
            _ => String::from_utf8_lossy(header.raw_value())
                .trim()
                .to_owned(),
        };
        (name, value)
    });
    let has_html = String::from_utf8_lossy(&received.data).contains("Content-Type: text/html");
    Arrived {
        envelope_to: received.envelope_to.clone(),
        headers: headers.collect(),
        text: parsed.body_text(0).unwrap_or_default().into_owned(),
        html: has_html.then(|| parsed.body_html(0).unwrap_or_default().into_owned()),
    }
}

fn call() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

fn message(to: &[&str]) -> Message {
    let to = to
        .iter()
        .map(|to| Address::parse(to).expect("an address"))
        .collect();
    let rendered = Rendered {
        subject: "Sign in to Pinler".to_owned(),
        text: "Open this single-use link to sign in. It expires in ten minutes.\n\nhttps://app.example.com/a".to_owned(),
        html: None,
    };
    Message::new(to, rendered)
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_mail_provider() {
    let bench = SmtpBench::start().await;
    conformance::provider(&bench).await;
    let logins = bench.server.logins();
    assert!(
        !logins.is_empty() && logins.iter().all(|user| user == "made-up-user"),
        "{logins:?}"
    );
}

#[tokio::test]
async fn the_envelope_comes_from_the_senders_address() {
    let bench = SmtpBench::start().await;
    bench
        .mail
        .send(&call(), message(&["marie@example.com"]))
        .await
        .expect("sent");
    let alerts = message(&["ops@example.com"]).sender(SenderName::ALERTS);
    bench.mail.send(&call(), alerts).await.expect("sent");
    let received = bench.server.received();
    let froms: Vec<&str> = received
        .iter()
        .map(|one| one.envelope_from.as_str())
        .collect();
    assert_eq!(froms, ["mail@example.com", "alerts@example.com"]);
    let first = read(&received[0]);
    assert_eq!(first.header("From"), Some("Pinler <mail@example.com>"));
}

#[tokio::test]
async fn a_refusal_never_carries_what_the_server_said() {
    let bench = SmtpBench::start().await;
    bench.server.next(Next::RefuseLogin);
    let refused = bench
        .mail
        .send(&call(), message(&["marie@example.com"]))
        .await
        .expect_err("refused");
    let shown = format!("{refused:?} {}", refused.log);
    for secret in ["secret-word", "made-up-user", "marie", "made-up refusal"] {
        assert!(!shown.contains(secret), "{shown}");
    }
    assert_eq!(details_of(&refused), " (EAUTH 535)");
}

#[tokio::test]
async fn a_silent_server_is_left_in_time_and_nothing_was_sent() {
    let server = TestServer::start(Offer::Clear).await;
    let url = format!(
        "smtp://127.0.0.1:{}?connectionTimeout=200&greetingTimeout=200",
        server.port
    );
    let (_, mail) = provider(&[(AUTH_URL, url), (AUTH_FROM, "mail@example.com".to_owned())]);
    server.next(Next::Silent);
    let started = std::time::Instant::now();
    let refused = mail
        .send(&call(), message(&["marie@example.com"]))
        .await
        .expect_err("silent");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Retry, codes::NOT_REACHED)
    );
    assert_eq!(server.received().len(), 0);
}

#[tokio::test]
async fn a_server_nobody_listens_on_is_tried_again_later() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("an address").port();
    drop(listener);
    let url = format!("smtp://127.0.0.1:{port}");
    let (_, mail) = provider(&[(AUTH_URL, url), (AUTH_FROM, "mail@example.com".to_owned())]);
    let refused = mail
        .send(&call(), message(&["marie@example.com"]))
        .await
        .expect_err("nobody");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Retry, codes::NOT_REACHED)
    );
    assert_eq!(details_of(&refused), " (ECONNECTION)");
}

#[tokio::test]
async fn starttls_is_used_when_the_server_offers_it() {
    let server = TestServer::start(Offer::StartTls).await;
    let url = format!(
        "smtp://made-up-user:secret-word@127.0.0.1:{}?tls.rejectUnauthorized=false",
        server.port
    );
    let (_, mail) = provider(&[(AUTH_URL, url), (AUTH_FROM, "mail@example.com".to_owned())]);
    mail.send(&call(), message(&["marie@example.com"]))
        .await
        .expect("sent");
    let received = server.received();
    assert!(received.len() == 1 && received[0].private, "{received:?}");
    assert_eq!(server.logins(), ["made-up-user"]);
}

#[tokio::test]
async fn a_certificate_nobody_vouches_for_stops_the_sender() {
    for offer in [Offer::StartTls, Offer::Implicit] {
        let server = TestServer::start(offer).await;
        is_not_believed(offer, &server, Vec::new()).await;
    }
}

/// The address of a private server.
fn private(offer: Offer, server: &TestServer) -> String {
    let scheme = match offer {
        Offer::Implicit => "smtps",
        Offer::Clear | Offer::StartTls => "smtp",
    };
    let port = server.port;
    format!("{scheme}://made-up-user:secret-word@127.0.0.1:{port}")
}

/// Neither the login nor the message reaches this server.
async fn is_not_believed(offer: Offer, server: &TestServer, certificates: Vec<Vec<u8>>) {
    let from = "mail@example.com".to_owned();
    let settings = [(AUTH_URL, private(offer, server)), (AUTH_FROM, from)];
    let (_, mail) = provider_trusting(&settings, certificates);
    let sent = mail.send(&call(), message(&["marie@example.com"])).await;
    let refused = sent.expect_err("not trusted");
    let why = (refused.kind, &*refused.code);
    assert_eq!(why, (Failure::Halt, codes::TLS_FAILED), "{offer:?}");
    let reached = (server.received().len(), server.logins());
    assert_eq!(reached, (0, Vec::new()), "{offer:?}");
}

#[tokio::test]
async fn a_certificate_from_the_authority_of_the_operator_is_believed() {
    for offer in [Offer::StartTls, Offer::Implicit] {
        let company = Authority::new();
        let shown = company.signs("127.0.0.1", |_| ());
        let server = TestServer::start_showing(offer, shown).await;
        let from = "mail@example.com".to_owned();
        let settings = [(AUTH_URL, private(offer, &server)), (AUTH_FROM, from)];
        let (_, mail) = provider_trusting(&settings, vec![company.certificate()]);
        let sent = mail.send(&call(), message(&["marie@example.com"])).await;
        sent.expect("sent");
        let received = server.received();
        let is_private = received.iter().all(|one| one.private);
        assert!(received.len() == 1 && is_private, "{offer:?}: {received:?}");
        assert_eq!(server.logins(), ["made-up-user"], "{offer:?}");
    }
}

/// The certificate is for another server, or out of date, or from somebody else's authority of the same name.
#[tokio::test]
async fn an_authority_of_the_operator_takes_no_other_check_away() {
    let expired = |own: &mut CertificateParams| {
        own.not_before = date_time_ymd(2020, 1, 1);
        own.not_after = date_time_ymd(2021, 1, 1);
    };
    for offer in [Offer::StartTls, Offer::Implicit] {
        let company = Authority::new();
        for shown in [
            company.signs("mail.example.com", |_| ()),
            company.signs("127.0.0.1", expired),
            Authority::new().signs("127.0.0.1", |_| ()),
        ] {
            let server = TestServer::start_showing(offer, shown).await;
            is_not_believed(offer, &server, vec![company.certificate()]).await;
        }
    }
}

const UNCHECKED: &str =
    "smtp://made-up-user:secret-word@mail.example.com?tls.rejectUnauthorized=false";

#[test]
fn the_operator_hears_that_an_address_turns_the_check_of_the_certificate_off() {
    let advice = |address: &str| {
        let from = "mail@example.com".to_owned();
        let (host, _) = provider(&[(AUTH_URL, address.to_owned()), (AUTH_FROM, from)]);
        MailSmtp.advice(&host)
    };
    assert_eq!(advice("smtp://mail.example.com"), None);
    let said = advice(UNCHECKED).expect("a warning");
    for needed in [
        AUTH_URL,
        "tls.rejectUnauthorized=false",
        "can read the mail",
        "PINLER_EXTRA_CA_CERTS",
    ] {
        assert!(said.contains(needed), "{needed}: {said}");
    }
    for secret in ["made-up-user", "secret-word", "example.com"] {
        assert!(!said.contains(secret), "{secret}: {said}");
    }
}

/// The address is a variable of the server. A workspace has no form for it, and what a workspace saved all the same is
/// not read.
#[test]
fn a_workspace_cannot_name_a_mail_server_here() {
    let manifest = MailSmtp.manifest();
    let forms = (
        manifest.settings.fields.len(),
        manifest.credentials.fields.len(),
    );
    assert_eq!(forms, (0, 0));
    let saved = [(AUTH_URL, UNCHECKED), (AUTH_FROM, "mail@example.com")];
    let settings = saved.map(|(name, value)| (name.to_owned(), json!(value)));
    let clock = Arc::new(FixedClock::at(TEST_NOW));
    let host = HostHandle::builder(manifest.id, clock)
        .settings(settings.into_iter().collect())
        .credentials(saved)
        .build();
    let refused = MailSmtp.configured(&host).expect_err("no server is set");
    assert_eq!(refused.kind, Failure::Halt);
    assert_eq!(MailSmtp.advice(&host), None);
}

#[tokio::test]
async fn smtps_talks_tls_from_the_first_byte() {
    let server = TestServer::start(Offer::Implicit).await;
    let url = format!(
        "smtps://127.0.0.1:{}?tls.rejectUnauthorized=false",
        server.port
    );
    let (_, mail) = provider(&[(AUTH_URL, url), (AUTH_FROM, "mail@example.com".to_owned())]);
    mail.send(&call(), message(&["marie@example.com"]))
        .await
        .expect("sent");
    assert!(server.received()[0].private);
}

#[tokio::test]
async fn require_tls_refuses_a_server_without_it_before_logging_in() {
    let server = TestServer::start(Offer::Clear).await;
    let url = format!(
        "smtp://made-up-user:secret-word@127.0.0.1:{}?requireTLS=true",
        server.port
    );
    let (_, mail) = provider(&[(AUTH_URL, url), (AUTH_FROM, "mail@example.com".to_owned())]);
    let refused = mail
        .send(&call(), message(&["marie@example.com"]))
        .await
        .expect_err("in the clear");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Halt, codes::TLS_FAILED)
    );
    assert_eq!(details_of(&refused), " (ETLS)");
    assert_eq!(server.logins(), Vec::<String>::new());
}

#[tokio::test]
async fn ignore_tls_stays_in_the_clear() {
    let server = TestServer::start(Offer::StartTls).await;
    let url = format!("smtp://127.0.0.1:{}?ignoreTLS=true", server.port);
    let (_, mail) = provider(&[(AUTH_URL, url), (AUTH_FROM, "mail@example.com".to_owned())]);
    mail.send(&call(), message(&["marie@example.com"]))
        .await
        .expect("sent");
    assert!(!server.received()[0].private);
}

#[tokio::test]
async fn direct_is_plain_smtp_as_it_was() {
    let server = TestServer::start(Offer::Clear).await;
    let url = format!("direct://127.0.0.1:{}", server.port);
    let (_, mail) = provider(&[(AUTH_URL, url), (AUTH_FROM, "mail@example.com".to_owned())]);
    mail.send(&call(), message(&["marie@example.com"]))
        .await
        .expect("sent");
    assert_eq!(server.received().len(), 1);
}

#[tokio::test]
async fn alerts_go_out_with_the_installations_sender_without_their_own() {
    let server = TestServer::start(Offer::Clear).await;
    let url = format!("smtp://127.0.0.1:{}", server.port);
    let (_, mail) = provider(&[(AUTH_URL, url), (AUTH_FROM, "mail@example.com".to_owned())]);
    let alerts = message(&["ops@example.com"]).sender(SenderName::ALERTS);
    mail.send(&call(), alerts).await.expect("sent");
    assert_eq!(server.received()[0].envelope_from, "mail@example.com");
}

#[tokio::test]
async fn a_sender_not_set_up_says_the_old_sentence_and_sends_nothing() {
    let server = TestServer::start(Offer::Clear).await;
    let url = format!("smtp://127.0.0.1:{}", server.port);
    let (_, mail) = provider(&[
        (ALERT_URL, url),
        (ALERT_FROM, "alerts@example.com".to_owned()),
    ]);
    let refused = mail
        .send(&call(), message(&["marie@example.com"]))
        .await
        .expect_err("not set up");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Halt, codes::SENDER_NOT_SET_UP)
    );
    assert_eq!(
        refused.person.as_deref(),
        Some("Sign-in mail is unavailable.")
    );
    let states = mail
        .senders(&call(), Nothing {})
        .await
        .expect("its senders");
    let installation = states
        .iter()
        .find(|state| state.name == SenderName::INSTALLATION)
        .expect("known");
    assert!(!installation.ready);
    assert_eq!(
        installation.problem.as_deref(),
        Some("Sign-in mail is unavailable.")
    );
    assert_eq!(server.conversations(), 0);
    assert!(ever_pinler_test_utils::is_old_sentence(
        "Sign-in mail is unavailable."
    ));
}

#[tokio::test]
async fn alerts_half_set_up_say_the_old_sentence() {
    let (_, mail) = provider(&[
        (AUTH_URL, "smtp://127.0.0.1:1".to_owned()),
        (AUTH_FROM, "mail@example.com".to_owned()),
        (ALERT_FROM, "alerts@example.com".to_owned()),
    ]);
    let states = mail
        .senders(&call(), Nothing {})
        .await
        .expect("its senders");
    let alerts = states
        .iter()
        .find(|state| state.name == SenderName::ALERTS)
        .expect("known");
    let sentence = "Set PINLER_ALERT_EMAIL_SMTP_URL and PINLER_ALERT_EMAIL_FROM, or the sign-in mail settings, to email research alerts.";
    assert_eq!(alerts.problem.as_deref(), Some(sentence));
    assert!(ever_pinler_test_utils::is_old_sentence(sentence));
}

#[test]
fn the_plugin_declares_what_it_reads() {
    assert_eq!(registration_problems(&MailSmtp), Vec::<String>::new());
    let manifest = MailSmtp.manifest();
    let problems = manifest.problems(&ever_pinler_plugin_api::Version::new(0, 1, 0));
    assert_eq!(problems, Vec::<String>::new());
    assert!(!manifest.fake);
    let names: Vec<&str> = manifest.env.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, [AUTH_URL, AUTH_FROM, ALERT_URL, ALERT_FROM]);
    let secrets: Vec<&str> = manifest
        .env
        .iter()
        .filter(|one| one.secret)
        .map(|one| one.name.as_str())
        .collect();
    assert_eq!(secrets, [AUTH_URL, ALERT_URL]);
    assert_eq!(<dyn Mail as Contract>::CONTRACT.to_string(), "mail@1");
}

#[test]
fn it_is_set_up_with_one_sender_and_not_without_any() {
    let set_up = |values: &[(&str, String)]| {
        let (host, _) = provider(values);
        MailSmtp.configured(&host)
    };
    assert!(
        set_up(&[
            (ALERT_URL, "smtps://mail.example.com".to_owned()),
            (ALERT_FROM, "a@example.com".to_owned())
        ])
        .is_ok()
    );
    let refused = set_up(&[]).expect_err("no sender");
    assert_eq!(refused.code, codes::SENDER_NOT_SET_UP);
    assert_eq!(refused.log, "PINLER_AUTH_SMTP_URL is not set");
    let own = (ALERT_FROM, "a@example.com".to_owned());
    let refused = set_up(&[own]).expect_err("no sender for alerts either");
    let expected =
        "PINLER_AUTH_SMTP_URL is not set, and for alerts PINLER_ALERT_EMAIL_SMTP_URL is not set";
    assert_eq!((refused.kind, &*refused.log), (Failure::Halt, expected));
}

/// Without its sender a wrong address is as good as none, and beside one it stops the start: the sign-in would offer
/// mails that never leave.
#[test]
fn an_address_of_no_use_beside_a_sender_is_a_mistake_and_never_repeated() {
    let address = "https://made-up:secret-word@mail.example.com";
    let set_up = |values: &[(&str, String)]| {
        let (host, _) = provider(values);
        MailSmtp.configured(&host).expect_err("wrong")
    };
    let half = set_up(&[(AUTH_URL, address.to_owned())]);
    let both = set_up(&[
        (AUTH_URL, address.to_owned()),
        (AUTH_FROM, "a@example.com".to_owned()),
        (ALERT_URL, "smtps://mail.example.com".to_owned()),
        (ALERT_FROM, "a@example.com".to_owned()),
    ]);
    assert_eq!((half.kind, both.kind), (Failure::Halt, Failure::Permanent));
    for refused in [half, both] {
        assert!(!refused.log.contains("secret-word"), "{}", refused.log);
        assert!(!refused.log.contains("made-up"), "{}", refused.log);
    }
}
