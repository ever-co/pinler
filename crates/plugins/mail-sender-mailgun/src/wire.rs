// SPDX-License-Identifier: Apache-2.0
//! The calls to Mailgun, in the form of its public pages
//! (<https://documentation.mailgun.com/docs/mailgun/api-reference/send/mailgun/messages/post-v3--domain-name--messages>).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_sender_api::{DomainName, Outgoing};
use ever_pinler_mail_service::{
    Told, address, ask, filled, headers, key, pause, read_json, sender_line, stream_word,
};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{Bytes, HttpAnswer, HttpRequest, Method};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use time::OffsetDateTime;
use url::form_urlencoded::Serializer;

use crate::refusals::REFUSALS;
use crate::{EU_HOST, HOST, fields};

/// The name of our key among the values that come back with every report.
pub(crate) const KEY_NAME: &str = "pinler-key";
/// The name of the stream among them. Mailgun has one way for everything, so this is only for the person who reads there.
const STREAM_NAME: &str = "pinler-stream";

/// The longest pause that is taken from an answer: a day.
const LONGEST_PAUSE: i64 = 24 * 60 * 60;

const WRONG_REGION: &str =
    "Write eu for a domain in the European Union, or leave the region empty.";
const WRONG_DOMAIN: &str = "Write the domain as it stands at Mailgun, such as mail.example.com, without http and without an address.";

pub(crate) fn api_key(host: &HostHandle) -> Answer<&str> {
    key(host, REFUSALS.service, fields::API_KEY)
}

/// The domain of the account. The error does not repeat what was typed.
pub(crate) fn domain(host: &HostHandle) -> Answer<DomainName> {
    let typed = filled(host, fields::DOMAIN).unwrap_or_default();
    DomainName::parse(&typed.to_ascii_lowercase()).map_err(|_| {
        let log = "the domain has another form";
        CallError::halt("not_complete", log).person(WRONG_DOMAIN)
    })
}

/// The host of the domain's region. The error does not repeat what was typed.
pub(crate) fn server(host: &HostHandle) -> Answer<&'static str> {
    let typed = filled(host, fields::REGION).unwrap_or_default();
    match typed.to_ascii_lowercase().as_str() {
        "" | "us" => Ok(HOST),
        "eu" => Ok(EU_HOST),
        _ => {
            let log = "the region is no word we know";
            Err(CallError::halt("not_complete", log).person(WRONG_REGION))
        }
    }
}

fn request(host: &HostHandle, method: Method, path: &[&str]) -> Answer<HttpRequest> {
    let sign_in = STANDARD.encode(format!("api:{}", api_key(host)?));
    let url = address(REFUSALS.service, server(host)?, path, &[])?;
    let request = HttpRequest::new(method, url);
    Ok(request
        .header("authorization", format!("Basic {sign_in}"))
        .header("accept", "application/json"))
}

/// The answer to a question that changes nothing there. None: Mailgun knows no such thing.
pub(crate) async fn read<T: DeserializeOwned>(
    host: &HostHandle,
    path: &[&str],
) -> Answer<Option<T>> {
    let answer = ask(host, request(host, Method::Get, path)?).await?;
    if answer.status == 404 {
        return Ok(None);
    }
    if !answer.is_success() {
        return Err(unread(&answer, host.now()));
    }
    let log = "Mailgun: an answer that cannot be read";
    let read = read_json(&answer);
    let read = read.ok_or_else(|| CallError::permanent("unreadable_answer", log));
    read.map(Some)
}

/// The call that hands a mail over.
pub(crate) fn hand_over_call(host: &HostHandle, mail: &Outgoing) -> Answer<HttpRequest> {
    let mut call = empty_mail(host)?;
    call.body = Bytes(form(mail)?.into_bytes());
    Ok(call)
}

/// The same call with nothing in it, so with nobody it could go to.
pub(crate) fn empty_mail(host: &HostHandle) -> Answer<HttpRequest> {
    let domain = domain(host)?;
    let call = request(host, Method::Post, &["v3", domain.as_str(), "messages"])?;
    Ok(call.header("content-type", "application/x-www-form-urlencoded"))
}

/// A mail as Mailgun takes it. Whatever the domain does otherwise, no link of this mail is changed and nothing in it
/// counts an open.
fn form(mail: &Outgoing) -> Answer<String> {
    let headers = headers(REFUSALS.service, mail)?;
    let mut form = Serializer::new(String::new());
    form.append_pair("from", &sender_line(&mail.from))
        .append_pair("to", mail.to.as_str())
        .append_pair("subject", &mail.subject)
        .append_pair("text", &mail.text);
    if let Some(html) = &mail.html {
        form.append_pair("html", html);
    }
    if let Some(address) = &mail.reply_to {
        form.append_pair("h:Reply-To", address.as_str());
    }
    for (name, value) in &headers {
        form.append_pair(&format!("h:{name}"), value.as_str().unwrap_or_default());
    }
    form.append_pair("h:Message-Id", mail.message_id.as_str())
        .append_pair(&format!("v:{KEY_NAME}"), mail.key.as_str())
        .append_pair(&format!("v:{STREAM_NAME}"), stream_word(mail.stream));
    for setting in ["o:tracking", "o:tracking-opens", "o:tracking-clicks"] {
        form.append_pair(setting, "no");
    }
    Ok(form.finish())
}

/// How Mailgun writes a failure. A sentence can repeat an address, so it is compared and never kept.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Refused {
    message: String,
}

/// The error of a mail that was not taken.
pub(crate) fn refused(answer: &HttpAnswer, now: OffsetDateTime) -> CallError {
    with_told(answer, now, |told| REFUSALS.error(told))
}

/// The error of a question that was not answered.
pub(crate) fn unread(answer: &HttpAnswer, now: OffsetDateTime) -> CallError {
    with_told(answer, now, |told| REFUSALS.unread(told))
}

/// Reads the sentence. It is compared in small letters and without quotes, because the pages write the same one in two
/// ways.
fn with_told(
    answer: &HttpAnswer,
    now: OffsetDateTime,
    error: impl Fn(&Told<'_>) -> CallError,
) -> CallError {
    let read: Refused = read_json(answer).unwrap_or_default();
    error(&Told {
        status: answer.status,
        word: "",
        says: &read.message.to_ascii_lowercase().replace('\'', ""),
        wait: pause(answer).or_else(|| until_reset(answer, now)),
    })
}

/// How many seconds are left until a limit opens again. Mailgun names the moment, in milliseconds since 1970.
fn until_reset(answer: &HttpAnswer, now: OffsetDateTime) -> Option<u64> {
    let opens: i64 = answer.header("x-ratelimit-reset")?.trim().parse().ok()?;
    let seconds = (opens / 1000).checked_sub(now.unix_timestamp())?;
    // The part of a second that was cut off counts as a whole one.
    let seconds = seconds.saturating_add(1).min(LONGEST_PAUSE);
    u64::try_from(seconds).ok().filter(|left| *left > 0)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;
    use url::Url;

    use super::*;

    #[test]
    fn a_pause_ends_when_the_limit_opens() {
        let now = datetime!(2026-12-24 12:00 UTC);
        let left = |value: &str| {
            let answer = HttpAnswer {
                status: 429,
                url: Url::parse("https://api.example.com/").expect("an address"),
                headers: vec![("x-ratelimit-reset".to_owned(), value.to_owned())],
                body: Bytes(Vec::new()),
            };
            until_reset(&answer, now)
        };
        let at = |seconds: i64| ((now.unix_timestamp() + seconds) * 1000 + 250).to_string();
        assert_eq!(left(&at(30)), Some(31));
        assert_eq!(left(&at(0)), Some(1));
        assert_eq!(left(&at(1_000_000)), Some(86_400));
        for nothing in [at(-30).as_str(), "soon", ""] {
            assert_eq!(left(nothing), None, "{nothing}");
        }
    }
}
