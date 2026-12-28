// SPDX-License-Identifier: Apache-2.0
//! The calls to Postmark, in the form of its public pages
//! (<https://postmarkapp.com/developer/api/email-api>).

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_sender_api::{Outgoing, Stream};
use ever_pinler_mail_service::{
    Told, address, filled, headers, key, pause, read_json, sender_line,
};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpAnswer, HttpRequest, Method};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::refusals::REFUSALS;
use crate::{HOST, fields};

/// The name of our key in the metadata of a mail. A name there has at most 20 signs.
pub(crate) const KEY_NAME: &str = "pinler-key";

/// The streams Postmark makes with every server.
const FIRST_SERVICE_STREAM: &str = "outbound";
const FIRST_BULK_STREAM: &str = "broadcast";

/// Which token a call shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Token {
    /// The one of the server, which sends.
    Server,
    /// The one of the whole account, which reads domains.
    Account,
}

pub(crate) fn server_token(host: &HostHandle) -> Answer<&str> {
    key(host, REFUSALS.service, fields::SERVER_TOKEN)
}

/// The name of a stream at the service.
pub(crate) fn stream_name(host: &HostHandle, stream: Stream) -> &str {
    let (field, first) = match stream {
        Stream::Service => (fields::SERVICE_STREAM, FIRST_SERVICE_STREAM),
        Stream::Bulk => (fields::BULK_STREAM, FIRST_BULK_STREAM),
    };
    filled(host, field).unwrap_or(first)
}

/// A call to this path, with the values of its address.
pub(crate) fn request(
    host: &HostHandle,
    token: Token,
    method: Method,
    path: &[&str],
    query: &[(&str, &str)],
) -> Answer<HttpRequest> {
    let (header, token) = match token {
        Token::Server => ("x-postmark-server-token", server_token(host)?),
        Token::Account => {
            let token = key(host, REFUSALS.service, fields::ACCOUNT_TOKEN)?;
            ("x-postmark-account-token", token)
        }
    };
    let request = HttpRequest::new(method, address(REFUSALS.service, HOST, path, query)?);
    Ok(request
        .header(header, token)
        .header("accept", "application/json"))
}

/// A mail as Postmark takes it. It counts no opens and no links.
pub(crate) fn body(mail: &Outgoing, stream: &str) -> Answer<Value> {
    let mut named = headers(REFUSALS.service, mail)?;
    named.insert("Message-ID".to_owned(), json!(mail.message_id.as_str()));
    named.insert("X-PM-KeepID".to_owned(), json!("true"));
    let headers = named.into_iter();
    let headers = headers.map(|(name, value)| json!({ "Name": name, "Value": value }));
    let headers: Vec<Value> = headers.collect();
    let mut body = json!({
        "From": sender_line(&mail.from),
        "To": mail.to.as_str(),
        "Subject": mail.subject,
        "TextBody": mail.text,
        "Headers": headers,
        "Metadata": { KEY_NAME: mail.key.as_str() },
        "MessageStream": stream,
        "TrackOpens": false,
        "TrackLinks": "None",
    });
    if let Some(html) = &mail.html {
        body["HtmlBody"] = json!(html);
    }
    if let Some(address) = &mail.reply_to {
        body["ReplyTo"] = json!(address.as_str());
    }
    Ok(body)
}

/// What Postmark says of a mail or of a failure. 0 is the number of a mail it took.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(crate) struct Verdict {
    /// The number of the failure.
    pub(crate) error_code: Option<u32>,
    /// Its sentence. It can repeat an address, so it is compared and never kept.
    pub(crate) message: String,
    /// The mail.
    #[serde(rename = "MessageID")]
    pub(crate) message_id: Option<String>,
}

/// The verdict of an answer: whether the mail was taken, and what else was said.
pub(crate) fn verdict(answer: &HttpAnswer) -> Answer<Verdict> {
    let read: Option<Verdict> = read_json(answer);
    let number = read.as_ref().and_then(|one| one.error_code);
    if let Some(said) = read
        && answer.is_success()
        && number == Some(0)
    {
        return Ok(said);
    }
    Err(refused(answer))
}

/// The error of a mail that was not taken.
fn refused(answer: &HttpAnswer) -> CallError {
    with_told(answer, |told| REFUSALS.error(told))
}

/// The error of a question that was not answered.
pub(crate) fn unread(answer: &HttpAnswer) -> CallError {
    with_told(answer, |told| REFUSALS.unread(told))
}

/// Reads what the service told. A yes with the number of a failure is a refusal like one with its status.
fn with_told(answer: &HttpAnswer, error: impl Fn(&Told<'_>) -> CallError) -> CallError {
    let read: Verdict = read_json(answer).unwrap_or_default();
    let number = read.error_code.filter(|number| *number > 0);
    let word = number.map_or_default(|number| number.to_string());
    let is_refusal_in_a_yes = answer.is_success() && number.is_some();
    error(&Told {
        status: if is_refusal_in_a_yes {
            422
        } else {
            answer.status
        },
        word: &word,
        says: &read.message,
        wait: pause(answer),
    })
}
