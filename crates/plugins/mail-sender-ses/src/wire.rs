// SPDX-License-Identifier: Apache-2.0
//! The calls to Amazon SES, version 2 of its interface
//! (<https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_SendEmail.html>).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_sender_api::Outgoing;
use ever_pinler_mail_sender_api::failure::{codes, failed};
use ever_pinler_mail_service::{Told, address, ask, filled, pause, read_json, stream_word};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{Bytes, HttpAnswer, HttpRequest, Method};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::refusals::{REFUSALS, SANDBOX};
use crate::signature::{Signer, Unsigned};
use crate::{account, fields};

/// The name of our key among the tags of a mail.
pub(crate) const KEY_TAG: &str = "pinler-key";
/// The name of the stream among them. SES has one way for everything, so this is only for the person who reads there.
const STREAM_TAG: &str = "pinler-stream";
/// What Amazon calls this service in a signature.
const SERVICE: &str = "ses";
const JSON: &str = "application/json";

/// The code of a key that may not read what was asked for.
pub(crate) const MAY_NOT_READ: &str = "key_may_not_read";
const NO_RIGHT_TO_READ: &str = "This key may not read this. Give its user the rights ses:GetAccount and ses:GetEmailIdentity, so that Pinler can read this.";

/// A signed call to this path. Its parts are words of ours or the name of a domain.
pub(crate) fn request(
    host: &HostHandle,
    method: Method,
    path: &[&str],
    body: Option<&Value>,
) -> Answer<HttpRequest> {
    let account = account::read(host)?;
    let server = account.region.mail_host();
    let path = [&["v2", "email"][..], path].concat();
    let url = address(REFUSALS.service, &server, &path, &[])?;
    let bytes = body.map_or_default(|body| body.to_string().into_bytes());
    let unsigned = Unsigned {
        method: if method == Method::Post {
            "POST"
        } else {
            "GET"
        },
        host: &server,
        path: url.path(),
        content_type: body.map(|_| JSON),
        body: &bytes,
    };
    let signer = Signer {
        key_id: account.key_id,
        secret: account.secret,
        region: account.region.as_str(),
        service: SERVICE,
    };
    let no_signature = || failed(codes::LOGIN_REFUSED, "Amazon SES: no signature");
    let signature = signer
        .sign(&unsigned, host.now())
        .ok_or_else(no_signature)?;
    let mut request = HttpRequest::new(method, url).header("accept", JSON);
    if body.is_some() {
        request = request.header("content-type", JSON);
    }
    request.body = Bytes(bytes);
    Ok(request
        .header("x-amz-date", signature.date)
        .header("authorization", signature.authorization))
}

/// The answer to a question that changes nothing there. None for something Amazon does not have.
pub(crate) async fn read<T: DeserializeOwned>(
    host: &HostHandle,
    path: &[&str],
) -> Answer<Option<T>> {
    let answer = ask(host, request(host, Method::Get, path, None)?).await?;
    if answer.status == 404 {
        return Ok(None);
    }
    if !answer.is_success() {
        return Err(unread(&answer));
    }
    let log = "Amazon SES: an answer that cannot be read";
    let unreadable = || CallError::permanent("unreadable_answer", log);
    read_json(&answer).map(Some).ok_or_else(unreadable)
}

/// A mail as SES takes it: its whole bytes, its one recipient, and our key as a tag that comes back with every report.
/// Opens are not counted and links are not changed, whatever the account does otherwise.
pub(crate) fn body(host: &HostHandle, mail: &Outgoing, bytes: &[u8]) -> Value {
    let mut body = json!({
        "FromEmailAddress": mail.from.address.as_str(),
        "Destination": { "ToAddresses": [mail.to.as_str()] },
        "Content": { "Raw": { "Data": STANDARD.encode(bytes) } },
        "EmailTags": [
            { "Name": KEY_TAG, "Value": mail.key.as_str() },
            { "Name": STREAM_TAG, "Value": stream_word(mail.stream) },
        ],
        "ConfigurationOverrides": {
            "Tracking": {
                "ClickTrackingEnabled": "DISABLED",
                "OpenTrackingEnabled": "DISABLED",
            },
        },
    });
    if let Some(name) = filled(host, fields::CONFIGURATION_SET) {
        body["ConfigurationSetName"] = json!(name);
    }
    body
}

/// How Amazon writes a failure. The sentence can repeat an address, so it is compared and never kept.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Failure {
    #[serde(rename = "__type")]
    kind: String,
    #[serde(alias = "Message")]
    message: String,
}

/// The error of a mail that was not taken.
pub(crate) fn refused(answer: &HttpAnswer, mail: &Outgoing) -> CallError {
    with_told(answer, |told| {
        let error = REFUSALS.error(told);
        let names = |address: &str| told.says.contains(address);
        let is_the_recipient = names(mail.to.as_str()) && !names(mail.from.address.as_str());
        if error.code == codes::DOMAIN_NOT_VERIFIED && is_the_recipient {
            return failed(codes::ACCOUNT_STOPPED, error.log).person(SANDBOX);
        }
        error
    })
}

/// The error of a question that was not answered. A key that may not read is known to Amazon, and nothing says that it may
/// not send: it stays in use.
fn unread(answer: &HttpAnswer) -> CallError {
    with_told(answer, |told| {
        if told.word == "AccessDeniedException" {
            let log = "Amazon SES: the key may not read this";
            return CallError::permanent(MAY_NOT_READ, log).person(NO_RIGHT_TO_READ);
        }
        REFUSALS.unread(told)
    })
}

fn with_told(answer: &HttpAnswer, error: impl Fn(&Told<'_>) -> CallError) -> CallError {
    let read: Failure = read_json(answer).unwrap_or_default();
    let word = answer.header("x-amzn-errortype").unwrap_or(&read.kind);
    error(&Told {
        status: answer.status,
        word: name_in(word),
        says: &read.message,
        wait: pause(answer),
    })
}

/// The name of a failure without what may stand around it, as in `space#Name:http://…`
/// (<https://smithy.io/2.0/aws/protocols/aws-restjson1-protocol.html>).
fn name_in(word: &str) -> &str {
    let before = word.split(':').next().unwrap_or(word);
    before.split('#').next_back().unwrap_or(before)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_failure_stands_alone() {
        for word in [
            "BadRequestException",
            "BadRequestException:http://internal.example.com/",
            "com.example#BadRequestException",
            "com.example#BadRequestException:http://internal.example.com/",
        ] {
            assert_eq!(name_in(word), "BadRequestException", "{word}");
        }
        assert_eq!(name_in(""), "");
    }
}
