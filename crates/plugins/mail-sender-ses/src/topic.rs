// SPDX-License-Identifier: Apache-2.0
//! The messages of a topic at Amazon SNS, and how they are proven
//! (<https://docs.aws.amazon.com/sns/latest/dg/sns-verify-signature-of-message-verify-message-signature.html>).
//!
//! SNS signs the values of a message and not its bytes, so the message is read first and believed afterwards: the topic
//! has to be the one of the account, the signature is of version 2 (RSA with SHA-256), its certificate comes from Amazon,
//! and the time that was signed is not old. Version 1 signs with SHA-1, which can be forged, so it is refused.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::RawRequest;
use ever_pinler_mail_sender_api::failure::{callback_refused, codes, failed};
use ever_pinler_mail_sender_api::proof::is_fresh;
use ever_pinler_mail_service::ask;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::HttpRequest;
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use url::Url;

use crate::account::Topic;
use crate::certificates::{self, Certificates};

/// How old a message may be. One that is tried again keeps the time of the first try, and so does one that waits because
/// the topic sends at a slower pace or because this server was away. SNS takes our refusal of an old one as the end of it,
/// so the window is two days and not the hour its longest delivery policy lasts. A message that somebody sends again in
/// that time brings the id of the first and counts once
/// (<https://docs.aws.amazon.com/sns/latest/dg/sns-message-delivery-retries.html>).
pub const WINDOW_MINUTES: u32 = 48 * 60;

/// What a person has to set at Amazon: without it SNS tries three times, 20 seconds apart, and then drops the report. More
/// than an hour is not to be had, so the dead-letter queue keeps the rest.
pub(crate) const KEEP_TRYING: &str = "When this server does not answer, Amazon drops a report after about a minute. So that no bounce is lost, set 50 retries, 60 seconds apart, in the delivery policy of the topic, and give its subscription a dead-letter queue.";

/// The version of a signature with SHA-256.
const SHA_256: &str = "2";
const WRONG_VERSION: &str = "The topic at Amazon SNS signs in the old way. Set its signature version to 2, then ask for the confirmation again.";

/// SNS writes it into a request that holds the report alone, without its signature
/// (<https://docs.aws.amazon.com/sns/latest/dg/sns-large-payload-raw-message-delivery.html>).
const IS_RAW: &str = "x-amz-sns-rawdelivery";
const RAW: &str = "The subscription at Amazon SNS has raw message delivery switched on, and then nothing proves a report. Switch it off.";

/// A message as SNS sends it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Message {
    #[serde(rename = "Type")]
    pub(crate) kind: String,
    /// A message that is sent again keeps it.
    #[serde(rename = "MessageId")]
    pub(crate) id: String,
    topic_arn: String,
    #[serde(rename = "Message")]
    pub(crate) content: String,
    subject: Option<String>,
    timestamp: String,
    token: Option<String>,
    #[serde(rename = "SubscribeURL")]
    subscribe_url: Option<String>,
    signature_version: String,
    signature: String,
    #[serde(rename = "SigningCertURL")]
    certificate: String,
}

/// Reads a message and proves that Amazon sent it for this topic.
pub(crate) async fn prove(
    host: &HostHandle,
    known: &Certificates,
    topic: &Topic,
    request: &RawRequest,
) -> Answer<(Message, OffsetDateTime)> {
    request.fits(false)?;
    if request.header(IS_RAW).is_ok_and(|told| told == "true") {
        return Err(callback_refused("raw delivery").person(RAW));
    }
    let message: Message =
        serde_json::from_slice(&request.body.0).map_err(|_| callback_refused("body"))?;
    if message.topic_arn != topic.arn {
        return Err(callback_refused("topic"));
    }
    if message.signature_version != SHA_256 {
        return Err(callback_refused("signature version").person(WRONG_VERSION));
    }
    let text = message.signed_text();
    let text = text.ok_or_else(|| callback_refused("kind"))?;
    let signature = STANDARD.decode(&message.signature);
    let signature = signature.map_err(|_| callback_refused("signature"))?;
    let address = certificates::address(&message.certificate, topic.region);
    let address = address.ok_or_else(|| callback_refused("certificate"))?;
    let certificate = known.at(host, &address).await?;
    if !certificate.signed(text.as_bytes(), &signature) {
        return Err(callback_refused("signature"));
    }
    let sent_at = OffsetDateTime::parse(&message.timestamp, &Rfc3339);
    let sent_at = sent_at.map_err(|_| callback_refused("time"))?;
    is_fresh(sent_at, host.now(), WINDOW_MINUTES)?;
    Ok((message, sent_at))
}

/// Says yes to a topic that asks whether it may send. The address is written here from the token, so nothing in the
/// message decides where the call goes.
pub(crate) async fn confirm(host: &HostHandle, topic: &Topic, message: &Message) -> Answer<()> {
    let no_address = || callback_refused("token");
    let token = message.token.as_deref().ok_or_else(no_address)?;
    let base = format!("https://{}/", topic.region.topic_host());
    let mut url = Url::parse(&base).map_err(|_| no_address())?;
    url.query_pairs_mut()
        .append_pair("Action", "ConfirmSubscription")
        .append_pair("TopicArn", &topic.arn)
        .append_pair("Token", token);
    let answer = ask(host, HttpRequest::get(url)).await?;
    if answer.is_success() {
        return Ok(());
    }
    // An error that is no refusal: SNS then asks once more.
    let log = format!("Amazon SNS: status {} for a yes", answer.status);
    Err(failed(codes::SERVER_BUSY, log))
}

impl Message {
    /// The text that was signed: the name and the value of each field on lines of their own, in the order of the names.
    /// None for a kind SNS does not send.
    fn signed_text(&self) -> Option<String> {
        let first = [
            ("Message", self.content.as_str()),
            ("MessageId", self.id.as_str()),
        ];
        let between: Vec<(&str, &str)> = match self.kind.as_str() {
            "Notification" => {
                let subject = self.subject.as_deref();
                let subject = subject.map(|text| ("Subject", text));
                let time = ("Timestamp", self.timestamp.as_str());
                subject.into_iter().chain([time]).collect()
            }
            "SubscriptionConfirmation" | "UnsubscribeConfirmation" => vec![
                ("SubscribeURL", self.subscribe_url.as_deref()?),
                ("Timestamp", self.timestamp.as_str()),
                ("Token", self.token.as_deref()?),
            ],
            _ => return None,
        };
        let last = [
            ("TopicArn", self.topic_arn.as_str()),
            ("Type", self.kind.as_str()),
        ];
        let fields = first.into_iter().chain(between).chain(last);
        let lines = fields.map(|(name, value)| format!("{name}\n{value}\n"));
        Some(lines.collect())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn message(kind: &str, more: &Value) -> Message {
        let mut body = json!({
            "Type": kind,
            "MessageId": "7",
            "TopicArn": "arn",
            "Message": "a\nb",
            "Timestamp": "2026-03-02T12:00:00.000Z",
            "SignatureVersion": "2",
            "Signature": "AAAA",
            "SigningCertURL": "https://example.com/",
        });
        for (name, value) in more.as_object().expect("fields") {
            body[name] = value.clone();
        }
        serde_json::from_value(body).expect("a message")
    }

    #[test]
    fn the_signed_text_has_the_fields_of_its_kind_in_order() {
        let time = "Timestamp\n2026-03-02T12:00:00.000Z\n";
        let plain = message("Notification", &json!({})).signed_text();
        let expected =
            format!("Message\na\nb\nMessageId\n7\n{time}TopicArn\narn\nType\nNotification\n");
        assert_eq!(plain, Some(expected));
        let with_subject = message("Notification", &json!({ "Subject": "s" })).signed_text();
        let expected = format!(
            "Message\na\nb\nMessageId\n7\nSubject\ns\n{time}TopicArn\narn\nType\nNotification\n"
        );
        assert_eq!(with_subject, Some(expected));
        let asks = json!({ "Token": "t", "SubscribeURL": "u" });
        let asked = message("SubscriptionConfirmation", &asks).signed_text();
        let expected = format!(
            "Message\na\nb\nMessageId\n7\nSubscribeURL\nu\n{time}Token\nt\nTopicArn\narn\n\
             Type\nSubscriptionConfirmation\n"
        );
        assert_eq!(asked, Some(expected));
    }

    #[test]
    fn a_kind_that_is_not_known_or_not_whole_has_no_text() {
        assert_eq!(message("Other", &json!({})).signed_text(), None);
        let no_token = message("SubscriptionConfirmation", &json!({ "SubscribeURL": "u" }));
        assert_eq!(no_token.signed_text(), None);
    }
}
