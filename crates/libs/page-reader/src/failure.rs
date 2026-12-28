// SPDX-License-Identifier: Apache-2.0
//! Why a page was not read, and the sentence a person gets for it.

use std::borrow::Cow;

use ever_pinler_plugin_api::outbound::Reason;
use url::Url;

const NOT_FETCHED: &str = "The address could not be fetched.";
const NO_ANSWER: &str = "The site did not answer in time.";
const NOT_PUBLIC: &str = "The site must resolve exclusively to public internet addresses.";
const OTHER_PORT: &str = "Only public web pages on ports 80 and 443 can be checked.";
const OUT_OF_SCOPE: &str = "The crawl is limited to public pages on the project domain.";
const DISALLOWED: &str = "Crawl disallowed by robots.txt.";
const DISALLOWED_HERE: &str =
    "This site's robots.txt does not allow Pinler's crawler (EverPinler) to read this page.";

/// Why one address was not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.in_a_crawl())]
pub enum Failure {
    /// The work reached one of its limits. What it read before still counts.
    Limit(&'static str),
    /// The address leads to a page of another site.
    OtherSite(Url),
    /// The robots file of the site forbids it.
    Disallowed,
    /// It belongs to another site, or uses a port that is none of the web.
    OutOfScope,
    /// What was read makes no sense, in a sentence for a person.
    Said(Cow<'static, str>),
    /// The guarded client got no answer.
    NoAnswer(Reason),
    /// It is no address.
    NoAddress,
}

impl Failure {
    /// What went wrong, in a sentence of its own.
    #[must_use]
    pub fn said(sentence: impl Into<Cow<'static, str>>) -> Self {
        Self::Said(sentence.into())
    }

    /// The sentence for a person. What has none of its own says only that nothing was read.
    #[must_use]
    pub fn sentence(&self) -> Cow<'static, str> {
        match self {
            Self::Limit(sentence) => Cow::Borrowed(sentence),
            Self::OtherSite(_) | Self::NoAddress => NOT_FETCHED.into(),
            Self::Disallowed => DISALLOWED_HERE.into(),
            Self::OutOfScope => OTHER_PORT.into(),
            Self::Said(sentence) => sentence.clone(),
            Self::NoAnswer(reason) => without_answer(*reason).into(),
        }
    }

    /// What stands beside a page or a sitemap that a crawl of a known site left out. The two rules of a crawl are named
    /// as they are there.
    #[must_use]
    pub fn in_a_crawl(&self) -> Cow<'static, str> {
        match self {
            Self::Disallowed => DISALLOWED.into(),
            Self::OtherSite(_) | Self::OutOfScope => OUT_OF_SCOPE.into(),
            _ => self.sentence(),
        }
    }
}

fn without_answer(reason: Reason) -> &'static str {
    match reason {
        Reason::NameNotFound => "The host name does not resolve. Check the address.",
        Reason::NameNotResolved => {
            "The host name could not be resolved right now. Try again in a minute."
        }
        Reason::ConnectionRefused => "The site refused the connection.",
        Reason::ConnectionClosed => "The site closed the connection.",
        Reason::ConnectionTimedOut | Reason::TimedOut => NO_ANSWER,
        Reason::CertificateExpired => "The site's TLS certificate has expired.",
        Reason::CertificateForAnotherName => {
            "The site's TLS certificate does not cover this host name."
        }
        Reason::CertificateNotVerified => "The site's TLS certificate could not be verified.",
        Reason::CertificateSelfSigned => "The site uses a self-signed TLS certificate.",
        Reason::AddressNotPublic => NOT_PUBLIC,
        Reason::PortNotAllowed => OTHER_PORT,
        _ => NOT_FETCHED,
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_golden_cases::{GoldenError, cases, check};
    use serde_json::Value;

    use super::*;

    /// The reason the guarded client gives where the old one gave this code.
    fn reason_of(code: &str) -> Option<Reason> {
        let reason = match code {
            "ENOTFOUND" => Reason::NameNotFound,
            "EAI_AGAIN" => Reason::NameNotResolved,
            "ECONNREFUSED" => Reason::ConnectionRefused,
            "ECONNRESET" => Reason::ConnectionClosed,
            "UND_ERR_CONNECT_TIMEOUT" => Reason::ConnectionTimedOut,
            "UND_ERR_HEADERS_TIMEOUT" => Reason::TimedOut,
            "CERT_HAS_EXPIRED" => Reason::CertificateExpired,
            "ERR_TLS_CERT_ALTNAME_INVALID" => Reason::CertificateForAnotherName,
            "UNABLE_TO_VERIFY_LEAF_SIGNATURE" => Reason::CertificateNotVerified,
            "DEPTH_ZERO_SELF_SIGNED_CERT" | "SELF_SIGNED_CERT_IN_CHAIN" => {
                Reason::CertificateSelfSigned
            }
            _ => return None,
        };
        Some(reason)
    }

    /// What an old error is here. Errors that only the old language has stand for one without a sentence.
    fn of_old(error: &Value) -> Failure {
        let text = |name: &str| error[name].as_str().unwrap_or_default().to_owned();
        let (kind, message) = (text("type"), text("message"));
        let own_code = error["code"].as_str();
        let code = own_code.or_else(|| error["causeCode"].as_str());
        match (kind.as_str(), message.as_str()) {
            ("PublicCheckError" | "AuditLimit", _) => return Failure::said(message),
            ("Error", DISALLOWED) => return Failure::Disallowed,
            ("Error", OUT_OF_SCOPE) => return Failure::OutOfScope,
            _ => {}
        }
        if ["TimeoutError", "AbortError"].contains(&text("name").as_str()) {
            return Failure::NoAnswer(Reason::TimedOut);
        }
        if let Some(reason) = code.and_then(reason_of) {
            return Failure::NoAnswer(reason);
        }
        if kind == "Error" {
            return Failure::said(message);
        }
        Failure::NoAnswer(Reason::Other)
    }

    #[test]
    fn every_failure_has_the_sentence_it_had() -> Result<(), GoldenError> {
        let sentence = |(error,): (Value,)| of_old(&error).sentence();
        check(cases!("public-tools/pages-failures"), sentence)
    }

    #[test]
    fn a_failure_nobody_worded_is_not_shown() {
        for reason in [
            Reason::Other,
            Reason::HostNotGranted,
            Reason::RequestNotValid,
        ] {
            assert_eq!(Failure::NoAnswer(reason).sentence(), NOT_FETCHED);
        }
        let elsewhere = Url::parse("https://elsewhere.example/").expect("an address");
        assert_eq!(Failure::OtherSite(elsewhere).sentence(), NOT_FETCHED);
    }
}
