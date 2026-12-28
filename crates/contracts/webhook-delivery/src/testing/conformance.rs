// SPDX-License-Identifier: Apache-2.0
//! The suite every provider of [`WebhookDelivery`] passes.
//!
//! A provider's test builds a [`Bench`]: the provider on the clock of [`TEST_NOW`], and a made-up site that answers
//! what the test asks. [`provider`] runs every promise below on it. The signatures are checked the way a site checks
//! them, from the docs, and not with the code that made them.

use std::fmt::Write as _;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::{Call, CallError, Contract, Failure};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;
use time::Duration;
use url::Url;

use crate::failure::{self, codes};
use crate::{
    Answered, Delivery, DeliveryId, EventName, Look, Looked, WebhookDelivery, WebhookSecret,
};

/// What the made-up site does with the next request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteAnswer {
    /// It answers this status.
    Status(u16),
    /// It takes the request and never answers.
    Silent,
    /// It takes no connection.
    Unreachable,
}

/// A request that reached the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrived {
    /// Where it went.
    pub url: Url,
    /// Its headers, names in lower case.
    pub headers: Vec<(String, String)>,
    /// Its body.
    pub body: String,
}

impl Arrived {
    /// The first header of this name.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut found = self
            .headers
            .iter()
            .filter(|(own, _)| own.eq_ignore_ascii_case(name));
        found.next().map(|(_, value)| value.as_str())
    }
}

/// What a suite needs of the provider it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The provider under test, on the clock of [`TEST_NOW`].
    fn delivery(&self) -> Arc<dyn WebhookDelivery>;

    /// The address of the made-up site.
    fn site(&self) -> Url;

    /// What the site does with the next request. After it the site answers 204 again.
    fn answer_next(&self, answer: SiteAnswer);

    /// Every request that reached the site since the bench was made, in their order.
    async fn arrived(&self) -> Vec<Arrived>;
}

/// 32 made-up bytes.
const KEY: [u8; 32] = [
    7, 44, 81, 118, 155, 192, 229, 10, 47, 84, 121, 158, 195, 232, 13, 50, 87, 124, 161, 198, 235,
    16, 53, 90, 127, 164, 201, 238, 19, 56, 93, 130,
];
const ID: &str = "0195a000-0000-7000-8000-00000000d001";
const EVENT: &str = "article.published";
const BODY: &str = r#"{"id":"0195a000-0000-7000-8000-000000000001","kind":"news","slug":"café","title":"Café notes"}"#;

fn call() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

fn secret() -> WebhookSecret {
    WebhookSecret::from_key(&KEY)
}

/// The event, signed by the caller at [`TEST_NOW`].
fn delivery(bench: &impl Bench) -> Delivery {
    let id = DeliveryId::new(ID).expect("an id");
    let event = EventName::new(EVENT).expect("a name");
    let signed = Delivery::sign(
        id,
        event,
        bench.site(),
        BODY.to_owned(),
        &secret(),
        TEST_NOW,
    );
    signed.expect("a signed delivery")
}

/// The request the last call left at the site, when it left one.
async fn sent(bench: &impl Bench, before: usize) -> Option<Arrived> {
    let arrived = bench.arrived().await;
    assert!(arrived.len() <= before + 1, "one call, one request");
    arrived.get(before).cloned()
}

async fn count(bench: &impl Bench) -> usize {
    bench.arrived().await.len()
}

fn hmac(key: &[u8], text: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any key");
    mac.update(text.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

/// What the docs of the first release tell a site to do.
fn signed_by_pinler(secret: &str, header: &str, body: &str) -> bool {
    let Some((time, signature)) = header
        .strip_prefix("t=")
        .and_then(|rest| rest.split_once(",v1="))
    else {
        return false;
    };
    let mut expected = String::new();
    for byte in hmac(secret.as_bytes(), &format!("{time}.{body}")) {
        write!(expected, "{byte:02x}").expect("a string takes it");
    }
    signature == expected
}

/// What the standard tells a site to do: any of the signatures, separated by spaces, may match.
fn signed_the_standard_way(arrived: &Arrived) -> bool {
    let id = arrived.header("webhook-id").expect("webhook-id");
    let time = arrived
        .header("webhook-timestamp")
        .expect("webhook-timestamp");
    let header = arrived
        .header("webhook-signature")
        .expect("webhook-signature");
    let expected = STANDARD.encode(hmac(&KEY, &format!("{id}.{time}.{}", arrived.body)));
    let mut signatures = header.split(' ').filter_map(|one| one.strip_prefix("v1,"));
    signatures.any(|signature| signature == expected)
}

fn is_failure(error: &CallError, kind: Failure, code: &str, person: Option<&str>) {
    assert_eq!(error.kind, kind, "{error:?}");
    assert_eq!(&*error.code, code, "{error:?}");
    assert_eq!(error.person.as_deref(), person, "{error:?}");
    assert!(!error.log.contains(secret().reveal()));
}

/// Everything below, one after the other, on one bench.
pub async fn provider(bench: &impl Bench) {
    looking_sends_nothing(bench).await;
    signed_both_ways(bench).await;
    any_2xx_is_delivered(bench).await;
    another_status_is_an_answer(bench).await;
    a_repeat_keeps_its_id(bench).await;
    a_silent_site(bench).await;
    an_unreachable_site(bench).await;
    refused_before_the_site(bench).await;
    a_signature_on_two_lines(bench).await;
    deadline_passed(bench).await;
    through_json(bench).await;
}

/// Whoever saves an address learns where it leads, and the site learns nothing.
pub async fn looking_sends_nothing(bench: &impl Bench) {
    let before = count(bench).await;
    let look = Look { url: bench.site() };
    let looked = bench.delivery().look(&call(), look).await;
    assert_eq!(looked, Ok(Looked { inside: false }));
    assert_eq!(count(bench).await, before);
}

/// The site gets the event with the headers of the first release and the standard ones, each signature right.
pub async fn signed_both_ways(bench: &impl Bench) {
    let before = count(bench).await;
    let answer = bench.delivery().deliver(&call(), delivery(bench)).await;
    assert_eq!(answer, Ok(Answered { status: 204 }));
    let arrived = sent(bench, before).await.expect("one request");
    assert_eq!(arrived.url, bench.site());
    assert_eq!(arrived.body, BODY);
    let time = TEST_NOW.unix_timestamp().to_string();
    assert_eq!(arrived.header("content-type"), Some("application/json"));
    assert_eq!(arrived.header("pinler-event"), Some(EVENT));
    assert_eq!(arrived.header("pinler-delivery"), Some(ID));
    assert_eq!(arrived.header("webhook-id"), Some(ID));
    assert_eq!(arrived.header("webhook-timestamp"), Some(time.as_str()));
    let old = arrived
        .header("pinler-signature")
        .expect("pinler-signature");
    assert!(old.starts_with(&format!("t={time},v1=")), "{old}");
    assert!(signed_by_pinler(secret().reveal(), old, &arrived.body));
    assert!(signed_the_standard_way(&arrived));
}

/// Any 2xx is delivered.
pub async fn any_2xx_is_delivered(bench: &impl Bench) {
    for status in [200, 201, 202, 299] {
        bench.answer_next(SiteAnswer::Status(status));
        let answer = bench.delivery().deliver(&call(), delivery(bench)).await;
        let answer = answer.expect("an answer");
        assert!(answer.delivered(), "{status}");
    }
}

/// Another status comes back as it is, a redirect too: nothing follows it.
pub async fn another_status_is_an_answer(bench: &impl Bench) {
    for status in [301, 302, 404, 500] {
        let before = count(bench).await;
        bench.answer_next(SiteAnswer::Status(status));
        let answer = bench.delivery().deliver(&call(), delivery(bench)).await;
        let answer = answer.expect("an answer");
        assert_eq!(answer, Answered { status });
        assert_eq!(answer.problem(), Some(failure::answered(status)));
        assert!(sent(bench, before).await.is_some());
    }
}

/// A repeat carries the id of the first try, so the site can skip it.
pub async fn a_repeat_keeps_its_id(bench: &impl Bench) {
    let before = count(bench).await;
    for _ in 0..2 {
        let answer = bench.delivery().deliver(&call(), delivery(bench)).await;
        assert!(answer.expect("an answer").delivered());
    }
    let arrived = bench.arrived().await;
    let ids: Vec<_> = arrived[before..]
        .iter()
        .map(|one| (one.header("pinler-delivery"), one.header("webhook-id")))
        .collect();
    assert_eq!(ids, [(Some(ID), Some(ID)), (Some(ID), Some(ID))]);
}

/// A site that took the request and never answered is tried again later, with the sentence of the first release.
pub async fn a_silent_site(bench: &impl Bench) {
    let before = count(bench).await;
    bench.answer_next(SiteAnswer::Silent);
    let error = bench.delivery().deliver(&call(), delivery(bench)).await;
    let error = error.expect_err("no answer");
    let sentence = failure::no_answer();
    is_failure(&error, Failure::Retry, codes::NO_ANSWER, Some(&sentence));
    assert_eq!(sentence, "The site did not answer within 10 seconds.");
    assert!(sent(bench, before).await.is_some());
}

/// A site that takes no connection is tried again later, with the sentence of the first release.
pub async fn an_unreachable_site(bench: &impl Bench) {
    let before = count(bench).await;
    bench.answer_next(SiteAnswer::Unreachable);
    let error = bench.delivery().deliver(&call(), delivery(bench)).await;
    let error = error.expect_err("not reached");
    let sentence = Some(failure::NOT_REACHED);
    is_failure(&error, Failure::Retry, codes::NOT_REACHED, sentence);
    assert_eq!(sent(bench, before).await, None);
}

/// A body that is no JSON is refused before anything goes out.
pub async fn refused_before_the_site(bench: &impl Bench) {
    let before = count(bench).await;
    let delivery = Delivery {
        body: "not json".to_owned(),
        ..delivery(bench)
    };
    let error = bench.delivery().deliver(&call(), delivery).await;
    let error = error.expect_err("refused");
    is_failure(&error, Failure::Permanent, codes::BAD_DELIVERY, None);
    assert_eq!(sent(bench, before).await, None);
}

/// A signature that cannot go into a header is refused before anything goes out.
pub async fn a_signature_on_two_lines(bench: &impl Bench) {
    let before = count(bench).await;
    let mut delivery = delivery(bench);
    delivery.signed.standard.push_str("\r\nx-extra: 1");
    let error = bench.delivery().deliver(&call(), delivery).await;
    let error = error.expect_err("refused");
    is_failure(&error, Failure::Permanent, codes::BAD_DELIVERY, None);
    assert_eq!(sent(bench, before).await, None);
}

/// A caller that stopped waiting sends nothing.
pub async fn deadline_passed(bench: &impl Bench) {
    let before = count(bench).await;
    let late = Call {
        deadline: TEST_NOW - Duration::SECOND,
        ..call()
    };
    let error = bench.delivery().deliver(&late, delivery(bench)).await;
    let error = error.expect_err("too late");
    is_failure(&error, Failure::Retry, codes::DEADLINE_PASSED, None);
    assert_eq!(sent(bench, before).await, None);
}

/// Behind its JSON form it answers the same, the sentences included. That form holds no secret.
pub async fn through_json(bench: &impl Bench) {
    let json = serde_json::to_string(&delivery(bench)).expect("a delivery");
    assert!(
        !json.contains(secret().reveal().trim_start_matches("whsec_")),
        "{json}"
    );
    let endpoint = <dyn WebhookDelivery as Contract>::endpoint(bench.delivery());
    let remote = <dyn WebhookDelivery as Contract>::remote(endpoint);
    let before = count(bench).await;
    let answer = remote.deliver(&call(), delivery(bench)).await;
    assert_eq!(answer, Ok(Answered { status: 204 }));
    let arrived = sent(bench, before).await.expect("one request");
    assert!(signed_the_standard_way(&arrived));
    bench.answer_next(SiteAnswer::Unreachable);
    let error = remote.deliver(&call(), delivery(bench)).await;
    let error = error.expect_err("not reached");
    is_failure(
        &error,
        Failure::Retry,
        codes::NOT_REACHED,
        Some(failure::NOT_REACHED),
    );
}
