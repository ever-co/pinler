// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a mail service in front of a mail server in memory, and says what a server that cannot be
//! used is missing. No test connects to a real server.

#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod support;

use std::sync::Arc;

use ever_pinler_core::contract::{CallError, Failure};
use ever_pinler_mail_sender_api::testing::{Bench as _, conformance};
use ever_pinler_mail_sender_api::{FindAsk, Found, MailSender as _, SendKey};
use ever_pinler_mail_service::testing::call;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::outbound::Reason;
use ever_pinler_plugin_api::plugin::{Plugin as _, Verified, registration_problems};
use ever_pinler_plugin_mail_sender_smtp::{KEY_HEADER, STREAM_HEADER, Smtp, SmtpSender};
use ever_pinler_smtp_talk::Step;
use ever_pinler_smtp_talk::testing::{Does, PlayedServer};
use ever_pinler_test_utils::TEST_NOW;

use crate::support::{HOST, PASSWORD, SmtpBench, USER, header, mail};

const BOTH: [&str; 2] = ["start", "later"];

/// An account at a server in memory.
fn at(server: PlayedServer, encryption: &'static str) -> SmtpBench {
    let wires = Arc::new(server.clone());
    SmtpBench::new(server, wires, encryption)
}

/// How sending ends when the server does this.
async fn refused(does: Does, encryption: &'static str) -> CallError {
    let bench = at(PlayedServer::default(), encryption);
    bench.server.next(does);
    let sender = SmtpSender::new(bench.handle());
    sender.send(&call(), mail("k-1")).await.expect_err("a no")
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_mail_service() {
    for encryption in BOTH {
        conformance::sender(&at(PlayedServer::default(), encryption)).await;
    }
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&Smtp), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Smtp.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    let needed = ["host", "user", "password"].into_iter().collect();
    assert!(manifest.credentials.is_complete(&needed));
    let fields = manifest.credentials.fields.iter();
    let variables = fields.filter(|one| one.variable.is_some());
    assert_eq!(variables.count(), 0, "no account of the operator stands in");
}

#[tokio::test]
async fn a_mail_arrives_whole_with_our_key_in_it() {
    for encryption in BOTH {
        let bench = at(PlayedServer::default(), encryption);
        let sender = SmtpSender::new(bench.handle());
        let sent = sender.send(&call(), mail("k-1")).await.expect("a yes");
        assert_eq!(sent.service_id.as_str(), sent.message_id.as_str());
        let arrived = bench.arrived();
        assert_eq!(arrived.len(), 1);
        assert_eq!(header(&arrived[0], KEY_HEADER), "k-1");
        assert_eq!(header(&arrived[0], STREAM_HEADER), "bulk");
        assert_eq!(header(&arrived[0], "Reply-To"), "ada@example.com");
        let lines: Vec<&str> = arrived[0].text.lines().collect();
        assert_eq!(lines, ["One line.", ".", "A line after a dot."]);
        let received = &bench.server.received()[0];
        assert_eq!(received.from, "ada@news.example.com");
        assert_eq!(
            bench.server.logins(),
            [(USER.to_owned(), PASSWORD.to_owned())]
        );
    }
}

#[tokio::test]
async fn before_the_encryption_a_server_learns_only_a_domain() {
    let bench = at(PlayedServer::default(), "later");
    let sender = SmtpSender::new(bench.handle());
    sender.send(&call(), mail("k-1")).await.expect("a yes");
    assert_eq!(
        bench.server.heard_openly(),
        ["EHLO news.example.com", "STARTTLS"]
    );
    let open = at(PlayedServer::without_encryption(), "later");
    let sender = SmtpSender::new(open.handle());
    let error = sender.send(&call(), mail("k-1")).await.expect_err("a no");
    assert_eq!(
        (&*error.code, error.kind),
        ("server_not_usable", Failure::Halt)
    );
    assert_eq!(
        (open.server.logins().len(), open.server.received().len()),
        (0, 0)
    );
}

#[tokio::test]
async fn the_line_says_whether_a_mail_may_go_again() {
    for encryption in BOTH {
        for step in [
            Step::Greeting,
            Step::SignIn,
            Step::Sender,
            Step::Recipient,
            Step::Text,
        ] {
            let error = refused(Does::Ends(step), encryption).await;
            let read = (&*error.code, error.kind);
            assert_eq!(read, ("not_reached", Failure::Retry), "{step:?}");
        }
        let inside = refused(Does::BreaksInside, encryption).await;
        assert_eq!(
            (&*inside.code, inside.kind),
            ("not_reached", Failure::Retry)
        );
        let after = refused(Does::Ends(Step::End), encryption).await;
        assert_eq!(
            (&*after.code, after.kind),
            ("outcome_unknown", Failure::Permanent)
        );
    }
}

#[tokio::test]
async fn a_server_that_repeats_the_password_brings_it_into_no_error() {
    for encryption in BOTH {
        let bench = at(PlayedServer::default(), encryption);
        for secret in bench.secrets() {
            for words in [format!("535 {secret}"), format!("535 5.7.8 {secret}")] {
                let words: &'static str = words.leak();
                for step in [Step::SignIn, Step::Sender, Step::End] {
                    let error = refused(Does::Says(step, words), encryption).await;
                    let said = format!("{error:?}");
                    assert!(!said.contains(&secret), "{step:?}: {said}");
                }
            }
        }
    }
}

#[tokio::test]
async fn a_server_that_cannot_be_used_says_which_reason_it_is() {
    let mut said = Vec::new();
    for reason in [Reason::AddressNotPublic, Reason::CertificateExpired] {
        let error = refused(Does::NotOpen(reason), "start").await;
        assert_eq!(
            (&*error.code, error.kind),
            ("server_not_usable", Failure::Halt)
        );
        assert!(!error.log.contains(HOST), "{}", error.log);
        said.push(error.person.expect("a sentence"));
    }
    assert!(said[0].contains("private network"), "{}", said[0]);
    assert!(said[1].contains("certificate"), "{}", said[1]);
}

#[tokio::test]
async fn the_check_of_an_account_signs_in_and_sends_nothing() {
    for encryption in BOTH {
        let bench = at(PlayedServer::default(), encryption);
        let verified = Smtp.verify(bench.handle()).await.expect("an answer");
        assert!(matches!(verified, Verified::Works { note: Some(_) }));
        assert_eq!(bench.server.logins().len(), 1);
        assert_eq!(bench.server.received().len(), 0);
        bench
            .server
            .next(Does::Says(Step::SignIn, "535 5.7.8 not you"));
        let verified = Smtp.verify(bench.handle()).await.expect("an answer");
        let Verified::Refused { sentence } = verified else {
            unreachable!("the password is wrong: {verified:?}");
        };
        let expected = "mail.test refused the sign-in. Check user name and password.";
        assert_eq!(sentence, expected);
        bench.server.next(Does::NotOpen(Reason::ConnectionTimedOut));
        let error = Smtp.verify(bench.handle()).await.expect_err("no answer");
        assert_eq!(error.kind, Failure::Retry, "the password may be right");
    }
}

#[tokio::test]
async fn a_mail_cannot_be_looked_up() {
    let bench = at(PlayedServer::default(), "start");
    let sender = SmtpSender::new(bench.handle());
    let key = SendKey::parse("k-1").expect("a key");
    let ask = FindAsk {
        key,
        since: TEST_NOW,
    };
    assert_eq!(sender.find(&call(), ask).await, Ok(Found::CannotSay));
    assert_eq!(bench.server.conversations(), 0);
}
