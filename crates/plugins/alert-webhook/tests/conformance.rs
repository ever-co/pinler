// SPDX-License-Identifier: Apache-2.0
//! The webhook channel passes the suite of its contract over a made-up site behind the signed webhooks, and its
//! settings say what to set.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_alert_sink_api::testing::conformance::{self, Arrived, Bench, OtherEnd};
use ever_pinler_alert_sink_api::{AlertDelivery, AlertSink, Receipt};
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{
    Answer, AnyContract, Call, CallError, Contract, ContractRef, Failure, Nothing,
};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::CallId;
use ever_pinler_core::name::PartId;
use ever_pinler_plugin_alert_webhook::{AlertWebhook, EVENT, SECRET, URL};
use ever_pinler_plugin_api::host::{Contracts, HostHandle};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use ever_pinler_webhook_delivery_api::{
    Answered, Delivery, Look, Looked, WebhookDelivery, WebhookSecret,
};
use time::Duration;

/// 32 made-up bytes, so that no text of a secret stands in the code.
const KEY: [u8; 32] = [
    3, 40, 77, 114, 151, 188, 225, 6, 43, 80, 117, 154, 191, 228, 9, 46, 83, 120, 157, 194, 231,
    12, 49, 86, 123, 160, 197, 234, 15, 52, 89, 126,
];
const SITE: &str = "https://alerts.example.com/hooks/pinler";

#[derive(Default)]
struct SiteState {
    arrived: Vec<Delivery>,
    next: Option<OtherEnd>,
    /// A status the site answers once, without taking the event.
    status: Option<u16>,
}

/// A site behind the signed webhooks of the installation, as the channel sees them.
#[derive(Clone, Default)]
struct MadeUpSite(Arc<Mutex<SiteState>>);

impl MadeUpSite {
    fn state(&self) -> MutexGuard<'_, SiteState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl WebhookDelivery for MadeUpSite {
    async fn deliver(&self, _: &Call, delivery: Delivery) -> Answer<Answered> {
        delivery.check()?;
        let mut state = self.state();
        if let Some(status) = state.status.take() {
            return Ok(Answered { status });
        }
        match state.next.take() {
            Some(OtherEnd::Busy) => Ok(Answered { status: 503 }),
            Some(OtherEnd::Refuse) => Ok(Answered { status: 410 }),
            Some(OtherEnd::Silent) => Err(CallError::retry("no_answer", "the site did not answer")),
            None => {
                state.arrived.push(delivery);
                Ok(Answered { status: 204 })
            }
        }
    }

    async fn look(&self, _: &Call, _: Look) -> Answer<Looked> {
        Ok(Looked { inside: false })
    }
}

/// The made-up site, and nothing else, for the channel to use.
struct OnlySite(MadeUpSite);

impl Contracts for OnlySite {
    fn find(&self, contract: &ContractRef) -> Answer<AnyContract> {
        if *contract != <dyn WebhookDelivery as Contract>::CONTRACT {
            return Err(CallError::halt(
                "not_offered",
                format!("nothing here offers {contract}"),
            ));
        }
        let site: Arc<dyn WebhookDelivery> = Arc::new(self.0.clone());
        Ok(AnyContract::new(site))
    }

    fn every(&self, contract: &ContractRef) -> Answer<Vec<(PartId, Answer<AnyContract>)>> {
        Ok(vec![(
            PartId::from_static("example.site"),
            self.find(contract),
        )])
    }
}

fn secret() -> String {
    WebhookSecret::from_key(&KEY).reveal().to_owned()
}

fn channel(pairs: &[(&str, String)], site: Option<&MadeUpSite>) -> Arc<dyn AlertSink> {
    let manifest = AlertWebhook.manifest();
    let source: HashMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    let env = Env::from_source(source).declared(&manifest.env);
    let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(env.expect("declared"));
    let host = match site {
        Some(site) => host.contracts(Arc::new(OnlySite(site.clone()))),
        None => host,
    };
    let mut registrar = Registrar::default();
    AlertWebhook.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host.build()).expect("the channel");
    contract.get::<dyn AlertSink>().expect("an alert channel")
}

fn settings() -> [(&'static str, String); 2] {
    [(URL, SITE.to_owned()), (SECRET, secret())]
}

struct WebhookBench {
    site: MadeUpSite,
    sink: Arc<dyn AlertSink>,
}

impl WebhookBench {
    fn new() -> Self {
        let site = MadeUpSite::default();
        let sink = channel(&settings(), Some(&site));
        Self { site, sink }
    }
}

#[async_trait]
impl Bench for WebhookBench {
    fn sink(&self) -> Arc<dyn AlertSink> {
        Arc::clone(&self.sink)
    }

    fn answer_next(&self, answer: OtherEnd) {
        self.site.state().next = Some(answer);
    }

    async fn arrived(&self) -> Vec<Arrived> {
        let arrived = self.site.state().arrived.clone().into_iter();
        let arrived = arrived.map(|delivery| Arrived {
            key: delivery.id.as_str().to_owned(),
            text: delivery.body,
        });
        arrived.collect()
    }
}

fn call() -> Call {
    Call::new(CallId(CountedIds::nth(0xA1EA)), TEST_NOW + Duration::MINUTE)
}

#[tokio::test]
async fn the_webhook_channel_keeps_the_rules_of_an_alert_channel() {
    conformance::sink(&WebhookBench::new()).await;
}

#[tokio::test]
async fn the_site_gets_the_bytes_of_the_event_signed_under_the_id_of_the_alert() {
    let bench = WebhookBench::new();
    let delivery = AlertDelivery::of(&conformance::event(1, "listing-removed")).expect("written");
    let bytes = delivery.bytes.clone();
    let taken = bench.sink.deliver(&call(), delivery).await;
    assert_eq!(taken, Ok(Receipt::default()));
    let arrived = bench.site.state().arrived.clone();
    let sent = arrived.first().expect("one delivery");
    assert_eq!(sent.url.as_str(), SITE);
    assert_eq!(sent.body, bytes);
    assert_eq!(sent.id.as_str(), "0195a000-0000-7000-8000-00000000a001");
    assert_eq!(sent.event.as_str(), EVENT);
    assert_eq!(sent.signed.timestamp, TEST_NOW.unix_timestamp());
    assert!(!sent.signed.standard.is_empty() && !sent.signed.old.is_empty());
}

#[tokio::test]
async fn an_answer_other_than_2xx_says_whether_to_try_again() {
    let bench = WebhookBench::new();
    let cases = [
        (408, Failure::Retry),
        (429, Failure::Retry),
        (502, Failure::Retry),
        (301, Failure::Permanent),
        (404, Failure::Permanent),
    ];
    for (status, kind) in cases {
        bench.site.state().status = Some(status);
        let delivery = AlertDelivery::of(&conformance::event(2, "run-failed")).expect("written");
        let error = bench
            .sink
            .deliver(&call(), delivery)
            .await
            .expect_err("not delivered");
        assert_eq!(error.kind, kind, "{status}: {error:?}");
    }
    assert_eq!(bench.site.state().arrived, []);
}

#[tokio::test]
async fn settings_that_do_not_hold_say_what_to_set() {
    let site = MadeUpSite::default();
    let cases = [
        (
            vec![(SECRET, secret())],
            Some(&site),
            "Set PINLER_ALERT_WEBHOOK_URL to the https address that receives research alerts.",
        ),
        (
            vec![
                (URL, "ftp://alerts.example.com".to_owned()),
                (SECRET, secret()),
            ],
            Some(&site),
            "Set PINLER_ALERT_WEBHOOK_URL to the https address that receives research alerts.",
        ),
        (
            vec![(URL, SITE.to_owned())],
            Some(&site),
            "Set PINLER_ALERT_WEBHOOK_SECRET to the secret research alerts are signed with.",
        ),
        (
            settings().to_vec(),
            None,
            "Research alerts by webhook need the signed webhooks of the installation.",
        ),
    ];
    for (pairs, site, sentence) in cases {
        let sink = channel(&pairs, site);
        let error = sink
            .check_settings(&call(), Nothing {})
            .await
            .expect_err("halted");
        assert_eq!(error.kind, Failure::Halt, "{error:?}");
        assert_eq!(error.person.as_deref(), Some(sentence));
        assert!(!error.log.contains(&secret()), "{error:?}");
    }
    assert_eq!(site.state().arrived, []);
}

#[test]
fn the_plugin_reads_its_own_secret_and_opens_nothing_else() {
    assert_eq!(registration_problems(&AlertWebhook), Vec::<String>::new());
    let manifest = AlertWebhook.manifest();
    assert!(!manifest.fake);
    assert_eq!(
        manifest.capabilities.len(),
        1,
        "{:?}",
        manifest.capabilities
    );
}
