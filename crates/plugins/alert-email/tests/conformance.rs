// SPDX-License-Identifier: Apache-2.0
//! The email channel passes the suite of its contract over the made-up mail, and its settings say what to set.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_alert_sink_api::testing::conformance::{self, Arrived, Bench, OtherEnd};
use ever_pinler_alert_sink_api::{AlertDelivery, AlertSink, Receipt};
use ever_pinler_alert_text::origin::PUBLIC_URL;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{
    Answer, AnyContract, Call, CallError, Contract, ContractRef, Failure, Nothing,
};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::CallId;
use ever_pinler_core::name::PartId;
use ever_pinler_mail_api::{Address, Mail, Message, MessageId, SenderName, SenderState, Sent};
use ever_pinler_plugin_alert_email::{AlertEmail, TO};
use ever_pinler_plugin_api::host::{Contracts, HostHandle};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::Duration;

/// What the made-up mail office took, and how it answers the next message.
#[derive(Default)]
struct Office {
    kept: Vec<Message>,
    next: Option<OtherEnd>,
    /// The recipients it refuses while it takes the others.
    refused: Vec<Address>,
}

/// A made-up mail office of the installation: it keeps what it takes, with the sender of alerts ready.
#[derive(Clone, Default)]
struct MadeUpMail(Arc<Mutex<Office>>);

impl MadeUpMail {
    fn office(&self) -> MutexGuard<'_, Office> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn kept(&self) -> Vec<Message> {
        self.office().kept.clone()
    }
}

#[async_trait]
impl Mail for MadeUpMail {
    async fn send(&self, _: &Call, message: Message) -> Answer<Sent> {
        let mut office = self.office();
        match office.next.take() {
            Some(OtherEnd::Busy) => Err(CallError::retry("busy", "the made-up office is busy")),
            Some(OtherEnd::Refuse) => Err(CallError::permanent(
                "refused",
                "the made-up office refused the message",
            )),
            Some(OtherEnd::Silent) => {
                office.kept.push(message);
                Err(CallError::outcome_unknown(
                    "the made-up office took the message and its answer was lost",
                ))
            }
            None => {
                let message_id = message.message_id.clone().expect("the channel names it");
                let recipients = message.to.clone().into_iter();
                let (rejected, accepted) = recipients.partition(|to| office.refused.contains(to));
                office.kept.push(message);
                Ok(Sent {
                    message_id,
                    accepted,
                    rejected,
                })
            }
        }
    }

    async fn senders(&self, _: &Call, _: Nothing) -> Answer<Vec<SenderState>> {
        Ok(vec![SenderState {
            name: SenderName::ALERTS,
            ready: true,
            problem: None,
        }])
    }
}

/// The made-up mail, and nothing else, for the channel to use.
struct OnlyMail(MadeUpMail);

impl Contracts for OnlyMail {
    fn find(&self, contract: &ContractRef) -> Answer<AnyContract> {
        if *contract != <dyn Mail as Contract>::CONTRACT {
            return Err(CallError::halt(
                "not_offered",
                format!("nothing here offers {contract}"),
            ));
        }
        let mail: Arc<dyn Mail> = Arc::new(self.0.clone());
        Ok(AnyContract::new(mail))
    }

    fn every(&self, contract: &ContractRef) -> Answer<Vec<(PartId, Answer<AnyContract>)>> {
        Ok(vec![(
            PartId::from_static("example.mail"),
            self.find(contract),
        )])
    }
}

fn channel(pairs: &[(&str, &str)], mail: Option<&MadeUpMail>) -> Arc<dyn AlertSink> {
    let manifest = AlertEmail.manifest();
    let source: HashMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(source).declared(&manifest.env);
    let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(env.expect("declared"));
    let host = match mail {
        Some(mail) => host.contracts(Arc::new(OnlyMail(mail.clone()))),
        None => host,
    };
    let mut registrar = Registrar::default();
    AlertEmail.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host.build()).expect("the channel");
    contract.get::<dyn AlertSink>().expect("an alert channel")
}

const SETTINGS: [(&str, &str); 2] = [
    (TO, "owner@example.com, team@example.com"),
    (PUBLIC_URL, "https://app.example.com/workspace"),
];

struct EmailBench {
    mail: MadeUpMail,
    sink: Arc<dyn AlertSink>,
}

impl EmailBench {
    fn new() -> Self {
        let mail = MadeUpMail::default();
        let sink = channel(&SETTINGS, Some(&mail));
        Self { mail, sink }
    }
}

#[async_trait]
impl Bench for EmailBench {
    fn sink(&self) -> Arc<dyn AlertSink> {
        Arc::clone(&self.sink)
    }

    fn answer_next(&self, answer: OtherEnd) {
        self.mail.office().next = Some(answer);
    }

    async fn arrived(&self) -> Vec<Arrived> {
        let kept = self.mail.kept().into_iter();
        let arrived = kept.map(|message| Arrived {
            key: message
                .message_id
                .map_or_else(String::new, |id| id.as_str().to_owned()),
            text: message.text,
        });
        arrived.collect()
    }
}

fn call() -> Call {
    Call::new(CallId(CountedIds::nth(0xA1E9)), TEST_NOW + Duration::MINUTE)
}

#[tokio::test]
async fn the_email_channel_keeps_the_rules_of_an_alert_channel() {
    conformance::sink(&EmailBench::new()).await;
}

#[tokio::test]
async fn one_message_to_every_address_with_the_sender_of_alerts() {
    let bench = EmailBench::new();
    let event = conformance::event(1, "rank-changed");
    let delivery = AlertDelivery::of(&event).expect("written");
    let answer = bench.sink.deliver(&call(), delivery).await;
    assert_eq!(answer, Ok(Receipt::default()));
    let kept = bench.mail.kept();
    assert_eq!(kept.len(), 1, "one message: {kept:?}");
    let message = kept.first().expect("one message");
    assert_eq!(message.sender, SenderName::ALERTS);
    let to =
        ["owner@example.com", "team@example.com"].map(|to| Address::parse(to).expect("an address"));
    assert_eq!(message.to, to);
    assert_eq!(
        message.subject,
        "Pinler alert: Organic rank moved up from 7 to 3"
    );
    let id = "<0195a000-0000-7000-8000-00000000a001@research-alerts.pinler>";
    let message_id = message.message_id.as_ref().map(MessageId::as_str);
    assert_eq!(message_id, Some(id));
    let auto = message
        .headers
        .iter()
        .find(|header| header.name == "Auto-Submitted");
    assert_eq!(
        auto.map(|header| header.value.as_str()),
        Some("auto-generated")
    );
    assert!(
        message.text.contains("https://app.example.com/projects/"),
        "{}",
        message.text
    );
    assert!(
        !message.text.contains("/workspace"),
        "the origin only: {}",
        message.text
    );
}

/// The operator finds the address by its place; the address itself belongs in no log.
#[tokio::test]
async fn a_recipient_the_mail_server_refuses_is_named_by_its_place() {
    let bench = EmailBench::new();
    let refused = Address::parse("team@example.com").expect("an address");
    bench.mail.office().refused = vec![refused];
    let delivery = AlertDelivery::of(&conformance::event(1, "run-failed")).expect("written");
    let receipt = bench.sink.deliver(&call(), delivery).await.expect("taken");
    assert_eq!(receipt.refused, ["recipient 2 of PINLER_ALERT_EMAIL_TO"]);
    assert_eq!(bench.mail.kept().len(), 1, "one message, for both");
}

#[tokio::test]
async fn settings_that_do_not_hold_say_what_to_set() {
    let mail = MadeUpMail::default();
    let cases = [
        (
            vec![],
            Some(&mail),
            "Set PINLER_ALERT_EMAIL_TO to one or more comma-separated email addresses.",
        ),
        (
            vec![(TO, "owner@example.com, not an address")],
            Some(&mail),
            "Set PINLER_ALERT_EMAIL_TO to one or more comma-separated email addresses.",
        ),
        (
            vec![
                (TO, "owner@example.com"),
                (PUBLIC_URL, "ftp://app.example.com"),
            ],
            Some(&mail),
            "Set PINLER_PUBLIC_URL to the origin of the web workspace.",
        ),
        (
            vec![(TO, "owner@example.com")],
            None,
            "Set PINLER_ALERT_EMAIL_SMTP_URL and PINLER_ALERT_EMAIL_FROM, or the sign-in mail settings, to email research alerts.",
        ),
    ];
    for (pairs, mail, sentence) in cases {
        let sink = channel(&pairs, mail);
        let error = sink
            .check_settings(&call(), Nothing {})
            .await
            .expect_err("halted");
        assert_eq!(error.kind, Failure::Halt, "{error:?}");
        assert_eq!(error.person.as_deref(), Some(sentence), "{pairs:?}");
        let delivery = AlertDelivery::of(&conformance::event(1, "run-failed")).expect("written");
        let refused = sink.deliver(&call(), delivery).await.expect_err("halted");
        assert_eq!(refused.kind, Failure::Halt, "{refused:?}");
    }
    assert_eq!(mail.kept(), []);
}

#[test]
fn the_plugin_sends_mail_and_opens_nothing_else() {
    assert_eq!(registration_problems(&AlertEmail), Vec::<String>::new());
    let manifest = AlertEmail.manifest();
    assert!(!manifest.fake);
    assert_eq!(
        manifest.capabilities.len(),
        1,
        "{:?}",
        manifest.capabilities
    );
}
