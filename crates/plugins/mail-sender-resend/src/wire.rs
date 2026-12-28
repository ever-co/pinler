// SPDX-License-Identifier: Apache-2.0
//! The calls to Resend, in the form of its public pages (<https://resend.com/docs/api-reference/emails/send-email>).

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_sender_api::Outgoing;
use ever_pinler_mail_service::{
    Told, address, ask, headers, key, pause, read_json, sender_line, stream_word,
};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpAnswer, HttpRequest, Method};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::refusals::REFUSALS;
use crate::{HOST, fields};

/// The name of our key among the tags of a mail.
pub(crate) const KEY_TAG: &str = "pinler-key";
/// The name of the stream among them. Resend has one way for everything, so this is only for the person who reads there.
const STREAM_TAG: &str = "pinler-stream";

/// The code of a key that may not read what was asked for. Resend says of such a key that it may send.
pub(crate) const MAY_NOT_READ: &str = "key_may_not_read";
const ONLY_SENDS: &str =
    "This key may only send. Make one with full access at Resend, so that Pinler can read this.";

pub(crate) fn api_key(host: &HostHandle) -> Answer<&str> {
    key(host, REFUSALS.service, fields::API_KEY)
}

/// A call to this path, with the values of its address.
pub(crate) fn request(
    host: &HostHandle,
    method: Method,
    path: &[&str],
    query: &[(&str, &str)],
) -> Answer<HttpRequest> {
    let bearer = format!("Bearer {}", api_key(host)?);
    let request = HttpRequest::new(method, address(REFUSALS.service, HOST, path, query)?);
    Ok(request
        .header("authorization", bearer)
        .header("accept", "application/json"))
}

/// The answer to a question that changes nothing there. One that cannot be read is an error, and the caller asks again.
pub(crate) async fn read<T: DeserializeOwned>(
    host: &HostHandle,
    path: &[&str],
    query: &[(&str, &str)],
) -> Answer<T> {
    let asked = request(host, Method::Get, path, query)?;
    let answer = ask(host, asked).await?;
    if !answer.is_success() {
        return Err(unread(&answer));
    }
    let log = "Resend: an answer that cannot be read";
    read_json(&answer).ok_or_else(|| CallError::permanent("unreadable_answer", log))
}

/// A mail as Resend takes it. It has no field for our `Message-ID`: Resend writes its own.
pub(crate) fn body(mail: &Outgoing) -> Answer<Value> {
    let mut body = json!({
        "from": sender_line(&mail.from),
        "to": [mail.to.as_str()],
        "subject": mail.subject,
        "text": mail.text,
        "headers": headers(REFUSALS.service, mail)?,
        "tags": [
            { "name": KEY_TAG, "value": mail.key.as_str() },
            { "name": STREAM_TAG, "value": stream_word(mail.stream) },
        ],
    });
    if let Some(html) = &mail.html {
        body["html"] = json!(html);
    }
    if let Some(address) = &mail.reply_to {
        body["reply_to"] = json!(address.as_str());
    }
    Ok(body)
}

/// How Resend writes a failure. The sentence can repeat an address, so it is compared and never kept.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Failure {
    name: String,
    message: String,
}

/// The error of a mail that was not taken.
pub(crate) fn refused(answer: &HttpAnswer) -> CallError {
    with_told(answer, |told| REFUSALS.error(told))
}

/// The error of a question that was not answered. A key that may only send is no wrong key: it stays in use.
fn unread(answer: &HttpAnswer) -> CallError {
    with_told(answer, |told| {
        if told.word == "restricted_api_key" && told.says.contains("restricted to only send") {
            let log = "Resend: the key may only send";
            return CallError::permanent(MAY_NOT_READ, log).person(ONLY_SENDS);
        }
        REFUSALS.unread(told)
    })
}

fn with_told(answer: &HttpAnswer, error: impl Fn(&Told<'_>) -> CallError) -> CallError {
    let read: Failure = read_json(answer).unwrap_or_default();
    error(&Told {
        status: answer.status,
        word: &read.name,
        says: &read.message,
        wait: pause(answer),
    })
}
