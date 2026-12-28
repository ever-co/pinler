// SPDX-License-Identifier: Apache-2.0
//! What every mail provider holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_mail_provider() {
//!     conformance::provider(&SmtpBench::start().await).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{AnyContract, Call, CallError, Contract, Failure, Nothing};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use time::Duration;

use crate::failure::codes;
use crate::{
    Address, Header, Mail, MailFailure, Message, MessageId, Rendered, SenderName, Sent, Stage,
    details_of,
};

/// A message as it reached the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrived {
    /// The recipients the server took it for.
    pub envelope_to: Vec<String>,
    /// Its headers, with their values decoded, in their order.
    pub headers: Vec<(String, String)>,
    /// Its text.
    pub text: String,
    /// Its HTML.
    pub html: Option<String>,
}

impl Arrived {
    /// The first header of this name, whatever its case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let found = headers.find(|(header, _)| header.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.as_str())
    }
}

/// What the server does with the next message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerAnswer {
    /// It takes the message.
    Accept,
    /// It answers 451 to the sender: try later.
    Busy,
    /// It answers 550 to every recipient.
    Refuse,
    /// It answers 550 to this recipient and takes the others.
    RefuseRecipient(String),
    /// It answers 535 to the login.
    RefuseLogin,
    /// It takes the whole message and closes the connection before it answers.
    LoseAnswer,
}

/// What a suite needs of the provider it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The provider under test, on the clock of [`TEST_NOW`], with the installation's sender and the alerts sender set
    /// up.
    fn mail(&self) -> Arc<dyn Mail>;

    /// What the server does with the next message. After it the server takes every message again.
    fn answer_next(&self, answer: ServerAnswer);

    /// Every message that reached the server since the bench was made, in their order.
    async fn arrived(&self) -> Vec<Arrived>;
}

fn call() -> Call {
    let [acme, _] = two_workspaces();
    Call {
        workspace: None,
        ..call_in(&acme)
    }
}

fn address(text: &str) -> Address {
    Address::parse(text).expect("an address")
}

const MARIE: &str = "marie@example.com";
const OPS: &str = "ops@example.com";

fn message() -> Message {
    let subject = "Pinler alert: Organic rank moved up from 7 to 3";
    let text = "Organic rank moved up from 7 to 3.\nObserved 2026-08-02 at 12:00 UTC.\n";
    message_of(subject, text, None)
}

fn message_of(subject: &str, text: &str, html: Option<&str>) -> Message {
    let rendered = Rendered {
        subject: subject.to_owned(),
        text: text.to_owned(),
        html: html.map(str::to_owned),
    };
    Message::new(vec![address(MARIE), address(OPS)], rendered)
}

/// The provider as callers get it: settled, so a lost answer of a message is never worth another try.
fn settled(bench: &impl Bench) -> Arc<dyn Mail> {
    let held = AnyContract::new::<dyn Mail>(bench.mail());
    held.get::<dyn Mail>().expect("the same contract")
}

/// Everything below, one after the other, on one bench.
pub async fn provider(bench: &impl Bench) {
    senders(bench).await;
    one_message_for_everybody(bench).await;
    text_and_html(bench).await;
    words_beyond_ascii(bench).await;
    stable_id(bench).await;
    made_id(bench).await;
    alerts_sender(bench).await;
    refused_before_the_server(bench).await;
    unknown_sender(bench).await;
    deadline_passed(bench).await;
    busy(bench).await;
    refused(bench).await;
    login_refused(bench).await;
    one_recipient_refused(bench).await;
    answer_lost(bench).await;
    through_json(bench).await;
}

/// Sends one message and gives back its answer and what arrived meanwhile.
async fn send(bench: &impl Bench, message: Message) -> (Result<Sent, CallError>, Vec<Arrived>) {
    send_with(bench, &call(), message).await
}

async fn send_with(
    bench: &impl Bench,
    call: &Call,
    message: Message,
) -> (Result<Sent, CallError>, Vec<Arrived>) {
    let before = bench.arrived().await.len();
    let answer = settled(bench).send(call, message).await;
    let arrived = bench.arrived().await;
    (answer, arrived.into_iter().skip(before).collect())
}

/// It says which senders it has, and asks no server for it.
pub async fn senders(bench: &impl Bench) {
    let states = settled(bench)
        .senders(&call(), Nothing {})
        .await
        .expect("its senders");
    for name in [SenderName::INSTALLATION, SenderName::ALERTS] {
        let state = states
            .iter()
            .find(|state| state.name == name)
            .expect("a known sender");
        assert!(state.ready, "{name} is set up: {:?}", state.problem);
    }
    assert_eq!(bench.arrived().await, [], "nothing was sent yet");
}

/// One message reaches every recipient once, with its subject, its text, its id and its headers. Everybody is in `To`.
pub async fn one_message_for_everybody(bench: &impl Bench) {
    let id = MessageId::new("0195a000-made-up", "research-alerts.pinler").expect("an id");
    let sent = message()
        .message_id(id.clone())
        .header(Header::auto_generated());
    let (answer, arrived) = send(bench, sent.clone()).await;
    let answer = answer.expect("sent");
    assert_eq!(answer.message_id, id);
    assert_eq!(answer.accepted, sent.to);
    assert_eq!(answer.rejected, []);
    let one = only(&arrived);
    assert_eq!(one.envelope_to, [MARIE, OPS]);
    assert_eq!(one.header("Subject"), Some(sent.subject.as_str()));
    assert_eq!(one.header("Message-ID"), Some(id.as_str()));
    assert_eq!(one.header("To"), Some("marie@example.com, ops@example.com"));
    assert_eq!(one.header("Auto-Submitted"), Some("auto-generated"));
    assert!(one.header("From").is_some_and(|from| from.contains('@')));
    assert!(one.header("Date").is_some());
    assert_eq!(lines(&one.text), lines(&sent.text));
    assert_eq!(one.html, None);
}

/// The one message that arrived.
fn only(arrived: &[Arrived]) -> &Arrived {
    assert_eq!(arrived.len(), 1, "one message arrived");
    &arrived[0]
}

/// Mail servers may end the last line differently; the lines themselves stay.
fn lines(text: &str) -> Vec<&str> {
    text.trim_end().lines().collect()
}

/// HTML travels beside the text, and each arrives as it was.
pub async fn text_and_html(bench: &impl Bench) {
    let text = "Open the run: https://app.example.com/projects/1/runs/2";
    let html = "<p>Open the run: <a href=\"https://app.example.com/projects/1/runs/2\">run</a></p>";
    let sent = message_of(&message().subject, text, Some(html));
    let (answer, arrived) = send(bench, sent.clone()).await;
    answer.expect("sent");
    let one = only(&arrived);
    assert_eq!(lines(&one.text), lines(&sent.text));
    let html = one.html.as_deref().expect("html");
    assert_eq!(lines(html), lines(sent.html.as_deref().unwrap_or_default()));
}

/// Words beyond ASCII arrive as they were written, in the subject and in the text.
pub async fn words_beyond_ascii(bench: &impl Bench) {
    let subject = "Réservation confirmée pour Zoë, Ærø und Grüße";
    let sent = message_of(
        subject,
        "Ça marche: l'équipe a reçu la réponse.\nΚαλημέρα. Добрый день.",
        None,
    );
    let (answer, arrived) = send(bench, sent.clone()).await;
    answer.expect("sent");
    let one = only(&arrived);
    assert_eq!(one.header("Subject"), Some(sent.subject.as_str()));
    assert_eq!(lines(&one.text), lines(&sent.text));
}

/// The same id twice is the same id twice, so a mail program shows the message once.
pub async fn stable_id(bench: &impl Bench) {
    let id = MessageId::new("0195a000-twice", "research-alerts.pinler").expect("an id");
    let mut ids = Vec::new();
    for _ in 0..2 {
        let (answer, arrived) = send(bench, message().message_id(id.clone())).await;
        answer.expect("sent");
        ids.extend(
            arrived
                .iter()
                .map(|one| one.header("Message-ID").map(str::to_owned)),
        );
    }
    let expected = Some(id.as_str().to_owned());
    assert_eq!(ids, [expected.clone(), expected]);
}

/// A message without an id gets one, and the caller learns which.
pub async fn made_id(bench: &impl Bench) {
    let (answer, arrived) = send(bench, message()).await;
    let answer = answer.expect("sent");
    let one = only(&arrived);
    assert_eq!(one.header("Message-ID"), Some(answer.message_id.as_str()));
}

/// The alerts sender sends as well.
pub async fn alerts_sender(bench: &impl Bench) {
    let (answer, arrived) = send(bench, message().sender(SenderName::ALERTS)).await;
    answer.expect("sent");
    assert_eq!(arrived.len(), 1);
}

/// A message no server should see is refused before the server hears of it.
pub async fn refused_before_the_server(bench: &impl Bench) {
    let two_lines = message_of("Pinler alert\r\nBcc: everyone@example.com", "Hello.", None);
    let mut nobody = message();
    nobody.to.clear();
    let mut planted = message();
    planted.headers.push(Header {
        name: "Bcc".to_owned(),
        value: "everyone@example.com".to_owned(),
    });
    for bad in [two_lines, nobody, planted] {
        let (answer, arrived) = send(bench, bad).await;
        let refused = answer.expect_err("refused");
        assert_eq!(
            (refused.kind, &*refused.code),
            (Failure::Permanent, codes::BAD_MESSAGE)
        );
        assert_eq!(arrived, []);
    }
}

/// A sender nobody set up is refused, and nothing is sent.
pub async fn unknown_sender(bench: &impl Bench) {
    let sender = SenderName::parse("newsletter").expect("a name");
    let (answer, arrived) = send(bench, message().sender(sender)).await;
    let refused = answer.expect_err("unknown");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Permanent, codes::UNKNOWN_SENDER)
    );
    assert_eq!(arrived, []);
}

/// A caller that stopped waiting gets nothing sent.
pub async fn deadline_passed(bench: &impl Bench) {
    let late = Call {
        deadline: TEST_NOW - Duration::SECOND,
        ..call()
    };
    let (answer, arrived) = send_with(bench, &late, message()).await;
    let refused = answer.expect_err("too late");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Retry, codes::DEADLINE_PASSED)
    );
    assert_eq!(arrived, []);
}

/// A busy server is tried again later.
pub async fn busy(bench: &impl Bench) {
    bench.answer_next(ServerAnswer::Busy);
    let (answer, arrived) = send(bench, message()).await;
    let refused = answer.expect_err("busy");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Retry, codes::SERVER_BUSY)
    );
    assert_eq!(
        MailFailure::of(&refused),
        Some(MailFailure::at(Stage::Envelope, Some(451)))
    );
    assert_eq!(arrived, []);
}

/// A refusal is final, and its log holds the stage and the number only.
pub async fn refused(bench: &impl Bench) {
    bench.answer_next(ServerAnswer::Refuse);
    let (answer, arrived) = send(bench, message()).await;
    let refused = answer.expect_err("refused");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Permanent, codes::REFUSED)
    );
    assert_eq!(details_of(&refused), " (EENVELOPE 550)");
    assert_eq!(arrived, []);
}

/// A refused login stops the sender until the operator changes it. Its log never holds the login.
pub async fn login_refused(bench: &impl Bench) {
    bench.answer_next(ServerAnswer::RefuseLogin);
    let (answer, arrived) = send(bench, message()).await;
    let refused = answer.expect_err("refused");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Halt, codes::LOGIN_REFUSED)
    );
    assert_eq!(refused.log, "EAUTH 535");
    assert_eq!(arrived, []);
}

/// One refused recipient keeps the message from nobody else, and the caller learns who was refused.
pub async fn one_recipient_refused(bench: &impl Bench) {
    bench.answer_next(ServerAnswer::RefuseRecipient(OPS.to_owned()));
    let (answer, arrived) = send(bench, message()).await;
    let answer = answer.expect("sent to the others");
    assert_eq!(answer.accepted, [address(MARIE)]);
    assert_eq!(answer.rejected, [address(OPS)]);
    let one = only(&arrived);
    assert_eq!(one.envelope_to, [MARIE]);
}

/// A message whose answer was lost may have arrived, so it is never sent again.
pub async fn answer_lost(bench: &impl Bench) {
    bench.answer_next(ServerAnswer::LoseAnswer);
    let (answer, arrived) = send(bench, message()).await;
    let lost = answer.expect_err("no answer");
    assert_eq!(
        (lost.kind, &*lost.code),
        (Failure::Permanent, "outcome_unknown")
    );
    assert!(arrived.len() <= 1);
}

/// Behind its JSON form it answers the same, refusals included.
pub async fn through_json(bench: &impl Bench) {
    let endpoint = <dyn Mail as Contract>::endpoint(bench.mail());
    let remote = <dyn Mail as Contract>::remote(endpoint);
    let id = MessageId::new("0195a000-json", "research-alerts.pinler").expect("an id");
    let answer = remote.send(&call(), message().message_id(id.clone())).await;
    assert_eq!(answer.expect("sent").message_id, id);
    bench.answer_next(ServerAnswer::LoseAnswer);
    let lost = remote
        .send(&call(), message())
        .await
        .expect_err("no answer");
    assert_eq!(&*lost.code, "outcome_unknown");
}
