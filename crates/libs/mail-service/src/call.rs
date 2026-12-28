// SPDX-License-Identifier: Apache-2.0
//! One call to a mail service.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_api::MessageId;
use ever_pinler_mail_sender_api::failure::{codes, failed, no_place};
use ever_pinler_mail_sender_api::{SentMail, ServiceId};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{
    CallOptions, HttpAnswer, HttpRequest, OutboundError, Reason, Redirects,
};
use serde::de::DeserializeOwned;

/// The longest wait for one answer.
const ANSWER_MS: u64 = 30_000;
/// The largest answer that is read. A list of domains is the longest one.
const LARGEST_ANSWER: u64 = 4 * 1024 * 1024;
/// The longest pause a service may ask for: a day.
const LONGEST_PAUSE: u64 = 24 * 60 * 60;

/// Hands a mail to the service. Any status is an answer. Without one the error says whether the mail may have left.
pub async fn hand_over(host: &HostHandle, request: HttpRequest) -> Answer<HttpAnswer> {
    let answer = host.http()?.send(limited(request)).await;
    answer.map_err(not_answered)
}

/// Asks the service for something that changes nothing there, so a call without an answer may always be made again.
pub async fn ask(host: &HostHandle, request: HttpRequest) -> Answer<HttpAnswer> {
    let answer = host.http()?.send(limited(request)).await;
    answer.map_err(|error| failed(codes::NOT_REACHED, error.log))
}

/// A service answers at the address its page names. One that leads elsewhere is not followed, because the key would go
/// there too.
fn limited(request: HttpRequest) -> HttpRequest {
    request.options(CallOptions {
        timeout_ms: ANSWER_MS,
        max_bytes: LARGEST_ANSWER,
        redirects: Redirects::Refuse,
        web_ports_only: true,
        ..CallOptions::default()
    })
}

/// What a call without an answer means for the mail in it.
fn not_answered(error: OutboundError) -> CallError {
    let code = match error.reason {
        Reason::NameNotFound
        | Reason::NameNotResolved
        | Reason::ConnectionRefused
        | Reason::ConnectionTimedOut
        | Reason::CertificateExpired
        | Reason::CertificateForAnotherName
        | Reason::CertificateNotVerified
        | Reason::CertificateSelfSigned
        | Reason::AddressNotPublic
        | Reason::PortNotAllowed
        | Reason::SchemeNotAllowed
        | Reason::HostNotGranted => codes::NOT_REACHED,
        Reason::NoPlace => return no_place(error.log),
        Reason::RequestNotValid => codes::MESSAGE_REFUSED,
        Reason::ConnectionClosed
        | Reason::TimedOut
        | Reason::TooLarge
        | Reason::RedirectRefused
        | Reason::TooManyRedirects
        | Reason::Other => codes::OUTCOME_UNKNOWN,
    };
    failed(code, error.log)
}

/// How many seconds the service asks to wait, when its answer says it.
#[must_use]
pub fn pause(answer: &HttpAnswer) -> Option<u64> {
    let seconds: u64 = answer.header("retry-after")?.trim().parse().ok()?;
    (seconds > 0).then_some(seconds.min(LONGEST_PAUSE))
}

/// The body read as `T`. None when it has another form.
#[must_use]
pub fn read_json<T: DeserializeOwned>(answer: &HttpAnswer) -> Option<T> {
    serde_json::from_slice(&answer.body.0).ok()
}

/// A mail the service took, under the id it answered. An answer that says yes and names no mail leaves open what
/// happened.
pub fn sent(service_id: Option<&str>, message_id: MessageId) -> Answer<SentMail> {
    let id = service_id.and_then(|text| ServiceId::new(text).ok());
    let unknown = || failed(codes::OUTCOME_UNKNOWN, "the answer names no mail");
    Ok(SentMail {
        service_id: id.ok_or_else(unknown)?,
        message_id,
    })
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use ever_pinler_plugin_api::outbound::Bytes;
    use url::Url;

    use super::*;

    fn answer(headers: &[(&str, &str)], body: &str) -> HttpAnswer {
        let header = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        HttpAnswer {
            status: 200,
            url: Url::parse("https://api.example.com/").expect("an address"),
            headers: headers.iter().map(header).collect(),
            body: Bytes(body.as_bytes().to_vec()),
        }
    }

    #[test]
    fn only_a_call_that_never_left_may_be_made_again() {
        let code = |reason| not_answered(OutboundError::new(reason, "api.example.com")).code;
        let nothing_left = [
            Reason::NameNotFound,
            Reason::NameNotResolved,
            Reason::ConnectionRefused,
            Reason::ConnectionTimedOut,
            Reason::CertificateNotVerified,
            Reason::AddressNotPublic,
            Reason::HostNotGranted,
        ];
        assert!(
            nothing_left
                .into_iter()
                .all(|reason| code(reason) == "not_reached")
        );
        assert_eq!(code(Reason::NoPlace), "no_place");
        let nobody_knows = [
            Reason::ConnectionClosed,
            Reason::TimedOut,
            Reason::TooLarge,
            Reason::RedirectRefused,
            Reason::Other,
        ];
        assert!(
            nobody_knows
                .into_iter()
                .all(|reason| code(reason) == "outcome_unknown")
        );
        assert_eq!(code(Reason::RequestNotValid), "message_refused");
        let kind = not_answered(OutboundError::new(Reason::TimedOut, "x")).kind;
        assert_eq!(kind, Failure::Permanent);
    }

    #[test]
    fn a_pause_is_the_one_the_service_names() {
        let after = |value| pause(&answer(&[("retry-after", value)], ""));
        assert_eq!(after("30"), Some(30));
        assert_eq!(after("999999"), Some(86_400));
        for nothing in ["0", "-1", "soon", "Wed, 21 Oct 2026 07:28:00 GMT"] {
            assert_eq!(after(nothing), None, "{nothing}");
        }
        assert_eq!(pause(&answer(&[], "")), None);
    }

    #[test]
    fn a_yes_without_an_id_is_not_known() {
        let ours = || MessageId::new("1", "example.com").expect("a number");
        let taken = sent(Some("m-1"), ours()).expect("a mail");
        assert_eq!(
            (taken.service_id.as_str(), taken.message_id),
            ("m-1", ours())
        );
        for nothing in [None, Some(""), Some("a\nb")] {
            let error = sent(nothing, ours()).expect_err("no id");
            assert_eq!(error.code, "outcome_unknown");
        }
        let number: Option<u8> = read_json(&answer(&[], "7"));
        assert_eq!(number, Some(7));
        assert_eq!(read_json::<u8>(&answer(&[], "{")), None);
    }
}
