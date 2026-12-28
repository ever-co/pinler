// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite of its contract, as every mail provider does.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_mail_api::testing::conformance::{self, Arrived, Bench, ServerAnswer};
use ever_pinler_mail_api::{Address, Mail};
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_mail_fake::{FakeMail, MailFake, NextAnswer};
use ever_pinler_test_utils::TEST_NOW;

struct FakeBench(FakeMail);

impl FakeBench {
    fn new() -> Self {
        Self(FakeMail::new(Arc::new(FixedClock::at(TEST_NOW))))
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn mail(&self) -> Arc<dyn Mail> {
        Arc::new(self.0.clone())
    }

    fn answer_next(&self, answer: ServerAnswer) {
        let next = match answer {
            ServerAnswer::Accept => return,
            ServerAnswer::Busy => NextAnswer::Busy,
            ServerAnswer::Refuse => NextAnswer::Refuse,
            ServerAnswer::RefuseLogin => NextAnswer::RefuseLogin,
            ServerAnswer::LoseAnswer => NextAnswer::LoseAnswer,
            ServerAnswer::RefuseRecipient(to) => {
                let to = Address::parse(&to).expect("an address");
                NextAnswer::RefuseRecipient(to)
            }
        };
        self.0.answer_next(next);
    }

    async fn arrived(&self) -> Vec<Arrived> {
        let kept = self.0.kept().into_iter();
        let arrived = kept.map(|kept| {
            let message = kept.message;
            let to = message.to.iter().map(Address::as_str).collect::<Vec<_>>();
            let mut headers = vec![
                ("From".to_owned(), kept.from.to_owned()),
                ("To".to_owned(), to.join(", ")),
                ("Subject".to_owned(), message.subject.clone()),
                (
                    "Date".to_owned(),
                    "Sun, 2 Aug 2026 12:00:00 +0000".to_owned(),
                ),
                ("Message-ID".to_owned(), kept.message_id.as_str().to_owned()),
            ];
            let extra = message
                .headers
                .iter()
                .map(|header| (header.name.clone(), header.value.clone()));
            headers.extend(extra);
            Arrived {
                envelope_to: kept
                    .accepted
                    .iter()
                    .map(|to| to.as_str().to_owned())
                    .collect(),
                headers,
                text: message.text,
                html: message.html,
            }
        });
        arrived.collect()
    }
}

#[tokio::test]
async fn the_fake_keeps_the_rules_of_a_mail_provider() {
    conformance::provider(&FakeBench::new()).await;
}

#[test]
fn the_plugin_is_a_fake_that_provides_mail() {
    let plugin = MailFake(FakeBench::new().0);
    assert_eq!(registration_problems(&plugin), Vec::<String>::new());
    let manifest = plugin.manifest();
    assert!(manifest.fake);
    assert_eq!(manifest.capabilities, [], "a fake opens nothing");
}
