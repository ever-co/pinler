// SPDX-License-Identifier: Apache-2.0
//! The calls to SendGrid, in the form of its public pages
//! (<https://www.twilio.com/docs/sendgrid/api-reference/mail-send/mail-send>).

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_sender_api::Outgoing;
use ever_pinler_mail_service::{
    Told, address, ask, filled, headers, key, pause, read_json, stream_word,
};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpAnswer, HttpRequest, Method};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::refusals::REFUSALS;
use crate::{EU_HOST, HOST, fields};

/// The name of our key among the values that come back with every report.
pub(crate) const KEY_NAME: &str = "pinler-key";
/// The name of the stream among them. SendGrid has one way for everything, so this is only for the person who reads there.
const STREAM_NAME: &str = "pinler-stream";

/// The code of a key that may not read what was asked for.
pub(crate) const MAY_NOT_READ: &str = "key_may_not_read";
const NO_RIGHT_TO_READ: &str = "This key may not read this. Give it read access to the sender authentication at SendGrid, so that Pinler can show the DNS records.";
const WRONG_REGION: &str =
    "Write eu for an account in the European Union, or leave the region empty.";

pub(crate) fn api_key(host: &HostHandle) -> Answer<&str> {
    key(host, REFUSALS.service, fields::API_KEY)
}

/// The host of the account's region. The error does not repeat what was typed.
pub(crate) fn server(host: &HostHandle) -> Answer<&'static str> {
    let typed = filled(host, fields::REGION).unwrap_or_default();
    match typed.to_ascii_lowercase().as_str() {
        "" | "global" => Ok(HOST),
        "eu" => Ok(EU_HOST),
        _ => {
            let log = "the region is no word we know";
            Err(CallError::halt("not_complete", log).person(WRONG_REGION))
        }
    }
}

/// A call to this path, with the values of its address.
pub(crate) fn request(
    host: &HostHandle,
    method: Method,
    path: &[&str],
    query: &[(&str, &str)],
) -> Answer<HttpRequest> {
    let bearer = format!("Bearer {}", api_key(host)?);
    let path = [&["v3"][..], path].concat();
    let url = address(REFUSALS.service, server(host)?, &path, query)?;
    let request = HttpRequest::new(method, url);
    Ok(request
        .header("authorization", bearer)
        .header("accept", "application/json"))
}

/// The answer to a question that changes nothing there.
pub(crate) async fn read<T: DeserializeOwned>(
    host: &HostHandle,
    path: &[&str],
    query: &[(&str, &str)],
) -> Answer<T> {
    let answer = ask(host, request(host, Method::Get, path, query)?).await?;
    read_out(&answer)
}

/// The answer to a question about the domains of the account. A key that may not read them is no wrong key: it stays in
/// use.
pub(crate) async fn read_domains<T: DeserializeOwned>(
    host: &HostHandle,
    query: &[(&str, &str)],
) -> Answer<T> {
    let path = ["whitelabel", "domains"];
    let answer = ask(host, request(host, Method::Get, &path, query)?).await?;
    if answer.status == 403 {
        let log = "SendGrid: the key may not read the domains";
        return Err(CallError::permanent(MAY_NOT_READ, log).person(NO_RIGHT_TO_READ));
    }
    read_out(&answer)
}

fn read_out<T: DeserializeOwned>(answer: &HttpAnswer) -> Answer<T> {
    if !answer.is_success() {
        return Err(with_told(answer, |told| REFUSALS.unread(told)));
    }
    let log = "SendGrid: an answer that cannot be read";
    read_json(answer).ok_or_else(|| CallError::permanent("unreadable_answer", log))
}

/// A mail as SendGrid takes it. Whatever the account does otherwise, nothing is added to this mail: no footer, no link to
/// unsubscribe, no other links and no picture that counts an open.
pub(crate) fn body(mail: &Outgoing) -> Answer<Value> {
    let mut headers = headers(REFUSALS.service, mail)?;
    headers.insert("Message-ID".to_owned(), json!(mail.message_id.as_str()));
    let mut from = json!({ "email": mail.from.address.as_str() });
    if let Some(name) = &mail.from.name {
        from["name"] = json!(name);
    }
    let mut content = vec![json!({ "type": "text/plain", "value": mail.text })];
    if let Some(html) = &mail.html {
        content.push(json!({ "type": "text/html", "value": html }));
    }
    let off = json!({ "enable": false });
    let mut body = json!({
        "personalizations": [{ "to": [{ "email": mail.to.as_str() }] }],
        "from": from,
        "subject": mail.subject,
        "content": content,
        "headers": headers,
        "custom_args": {
            KEY_NAME: mail.key.as_str(),
            STREAM_NAME: stream_word(mail.stream),
        },
        "mail_settings": { "footer": off },
        "tracking_settings": {
            "click_tracking": { "enable": false, "enable_text": false },
            "open_tracking": off,
            "subscription_tracking": off,
            "ganalytics": off,
        },
    });
    if let Some(address) = &mail.reply_to {
        body["reply_to"] = json!({ "email": address.as_str() });
    }
    Ok(body)
}

/// How SendGrid writes a failure. A sentence can repeat an address, so it is compared and never kept.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Failures {
    errors: Vec<Failure>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Failure {
    message: String,
    /// Where in the mail the fault is, such as `personalizations.0.to.0.email`.
    field: Option<String>,
}

/// The error of a mail that was not taken.
pub(crate) fn refused(answer: &HttpAnswer) -> CallError {
    with_told(answer, |told| REFUSALS.error(told))
}

/// Reads the first failure. Its sentence is compared in small letters, because the pages write the same one in two ways.
fn with_told(answer: &HttpAnswer, error: impl Fn(&Told<'_>) -> CallError) -> CallError {
    let read: Failures = read_json(answer).unwrap_or_default();
    let first = read.errors.into_iter().next().unwrap_or_default();
    error(&Told {
        status: answer.status,
        word: part_of(first.field.as_deref().unwrap_or_default()),
        says: &first.message.to_ascii_lowercase(),
        wait: pause(answer),
    })
}

/// The part of a mail a fault is in, such as `to` or `subject`.
fn part_of(field: &str) -> &str {
    let mut names = field.split('.');
    match names.next() {
        Some("personalizations") => names.nth(1).unwrap_or_default(),
        name => name.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_is_in_one_part_of_the_mail() {
        for (field, part) in [
            ("personalizations.0.to.0.email", "to"),
            ("personalizations.0.to", "to"),
            ("personalizations", ""),
            ("from.email", "from"),
            ("subject", "subject"),
            ("", ""),
        ] {
            assert_eq!(part_of(field), part, "{field}");
        }
    }
}
