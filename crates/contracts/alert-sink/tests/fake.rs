// SPDX-License-Identifier: Apache-2.0
//! The channel in memory passes the suite of its contract, as every alert channel does.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_alert_sink_api::AlertSink;
use ever_pinler_alert_sink_api::testing::conformance::{self, Arrived, Bench, OtherEnd};
use ever_pinler_alert_sink_api::testing::fake::{FakeSink, NextAnswer};
use ever_pinler_core::clock::FixedClock;
use ever_pinler_test_utils::TEST_NOW;

struct FakeBench(FakeSink);

impl FakeBench {
    fn new() -> Self {
        Self(FakeSink::new(Arc::new(FixedClock::at(TEST_NOW))))
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn sink(&self) -> Arc<dyn AlertSink> {
        Arc::new(self.0.clone())
    }

    fn answer_next(&self, answer: OtherEnd) {
        let next = match answer {
            OtherEnd::Busy => NextAnswer::Busy,
            OtherEnd::Refuse => NextAnswer::Refuse,
            OtherEnd::Silent => NextAnswer::Silent,
        };
        self.0.answer_next(next);
    }

    async fn arrived(&self) -> Vec<Arrived> {
        let received = self.0.received().into_iter();
        let arrived = received.map(|held| Arrived {
            key: held.id.to_string(),
            text: held.bytes,
        });
        arrived.collect()
    }
}

#[tokio::test]
async fn the_fake_keeps_the_rules_of_an_alert_channel() {
    conformance::sink(&FakeBench::new()).await;
}

#[tokio::test]
async fn the_fake_holds_the_bytes_it_was_given() {
    let bench = FakeBench::new();
    conformance::every_kind_arrives(&bench).await;
    let received = bench.0.received();
    let first = received.first().map(|held| held.bytes.as_str());
    assert!(
        first.is_some_and(|bytes| bytes.starts_with(r#"{"version":1,"id":""#)),
        "{first:?}"
    );
}
