// SPDX-License-Identifier: Apache-2.0
//! The standard signature is checked by the library of the standard, which is not ours: with one secret, with both while a
//! site changes from one to the next, and after it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use ever_pinler_test_utils::TEST_NOW;
use ever_pinler_webhook_delivery_api::signature::headers;
use ever_pinler_webhook_delivery_api::{Delivery, DeliveryId, EventName, Secrets, WebhookSecret};
use http::{HeaderMap, HeaderName, HeaderValue};
use standardwebhooks::{Webhook, WebhookError};
use time::Duration;

const BODY: &str = r#"{"type":"subscriber.confirmed.v1","data":{"contactId":"0195a000-0000-7000-8000-000000000001"}}"#;

/// What a site does with the headers and the body it got, with the secret it knows.
fn checked(delivery: &Delivery, secret: &WebhookSecret) -> Result<(), WebhookError> {
    checked_after(delivery, secret, Duration::SECOND)
}

fn checked_after(
    delivery: &Delivery,
    secret: &WebhookSecret,
    later: Duration,
) -> Result<(), WebhookError> {
    let site = Webhook::new(secret.reveal()).expect("a secret the library reads");
    let sent = headers(delivery).into_iter().map(|(name, value)| {
        let name = HeaderName::try_from(name).expect("the name of a header");
        (name, HeaderValue::try_from(value).expect("one line"))
    });
    let headers: HeaderMap = sent.collect();
    let now = (TEST_NOW + later).unix_timestamp();
    site.verify_with_timestamp(delivery.body.as_bytes(), &headers, now)
}

fn signed<'a>(secrets: impl Into<Secrets<'a>>) -> Delivery {
    let id = DeliveryId::new("0195a000-0000-7000-8000-00000000d001").expect("an id");
    let event = EventName::new("subscriber.confirmed.v1").expect("a name");
    let url = "https://shop.example/pinler".parse().expect("an address");
    Delivery::sign(id, event, url, BODY.to_owned(), secrets, TEST_NOW).expect("a signed delivery")
}

#[test]
fn a_new_secret_leaves_no_gap() {
    let before = WebhookSecret::from_key(&[7; 32]);
    let new = WebhookSecret::from_key(&[8; 32]);
    let other = WebhookSecret::from_key(&[9; 32]);
    let refused = Err(WebhookError::InvalidSignature);

    let first = signed(&before);
    assert_eq!(checked(&first, &before), Ok(()));
    assert_eq!(checked(&first, &new), refused);

    let changing = signed(Secrets::changing(&new, &before));
    assert_eq!(checked(&changing, &before), Ok(()));
    assert_eq!(checked(&changing, &new), Ok(()));
    assert_eq!(checked(&changing, &other), refused);

    let after = signed(&new);
    assert_eq!(checked(&after, &before), refused);
    assert_eq!(checked(&after, &new), Ok(()));
}

#[test]
fn a_changed_body_and_an_old_event_are_refused() {
    let secret = WebhookSecret::from_key(&[7; 32]);
    let mut changed = signed(&secret);
    changed.body = BODY.replace("confirmed", "erased");
    assert_eq!(
        checked(&changed, &secret),
        Err(WebhookError::InvalidSignature)
    );
    let late = checked_after(&signed(&secret), &secret, Duration::minutes(6));
    assert_eq!(late, Err(WebhookError::TimestampTooOldError));
}
