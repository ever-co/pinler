// SPDX-License-Identifier: Apache-2.0
//! The certificates Amazon signs the messages of a topic with.
//!
//! A message names the address of its certificate, so the address decides whom we believe. Only one form of it counts:
//! encrypted, at the host of the topics in the region of the topic, with the name Amazon gives these files. What the
//! connection proves is then that the key is Amazon's.

use std::sync::{Mutex, MutexGuard, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::failure::{callback_refused, codes, failed};
use ever_pinler_mail_service::ask;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpAnswer, HttpRequest};
use rustls_pki_types::CertificateDer;
use time::{Duration, OffsetDateTime};
use url::Url;
use webpki::EndEntityCert;
use webpki::ring::RSA_PKCS1_2048_8192_SHA256;

use crate::regions::Region;

/// How long a certificate is used without asking for it again. Each one has an address of its own, so this only ends the
/// use of one that Amazon took away.
const KEPT_FOR: Duration = Duration::hours(24);
/// How many are kept. Amazon changes them about once a year.
const MOST_KEPT: usize = 16;

/// The certificates that were used, so that not every report asks for one. All accounts share them, because they are
/// Amazon's and hold nothing of an account.
#[derive(Debug, Default)]
pub(crate) struct Certificates(Mutex<Vec<Kept>>);

#[derive(Debug)]
struct Kept {
    address: Url,
    certificate: Certificate,
    until: OffsetDateTime,
}

/// A certificate in its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Certificate(Vec<u8>);

impl Certificates {
    /// The certificate at this address.
    pub(crate) async fn at(&self, host: &HostHandle, address: &Url) -> Answer<Certificate> {
        let now = host.now();
        if let Some(kept) = self.kept(address, now) {
            return Ok(kept);
        }
        let answer = ask(host, HttpRequest::get(address.clone())).await?;
        let certificate = certificate_in(&answer)?;
        self.keep(address, &certificate, now);
        Ok(certificate)
    }

    fn list(&self) -> MutexGuard<'_, Vec<Kept>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn kept(&self, address: &Url, now: OffsetDateTime) -> Option<Certificate> {
        let list = self.list();
        let is_it = |one: &&Kept| one.address == *address && now < one.until;
        list.iter().find(is_it).map(|one| one.certificate.clone())
    }

    fn keep(&self, address: &Url, certificate: &Certificate, now: OffsetDateTime) {
        let mut list = self.list();
        list.retain(|one| one.address != *address && now < one.until);
        if list.len() == MOST_KEPT {
            list.remove(0);
        }
        list.push(Kept {
            address: address.clone(),
            certificate: certificate.clone(),
            until: now + KEPT_FOR,
        });
    }
}

/// The address of a certificate, when it is one of Amazon's for this region.
pub(crate) fn address(typed: &str, region: Region) -> Option<Url> {
    let url = Url::parse(typed).ok()?;
    let name = url.path().strip_prefix("/SimpleNotificationService-")?;
    let name = name.strip_suffix(".pem")?;
    let is_name = !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric());
    // Written again from its parts, an address with a port, a user, a query or another host is another text.
    let whole = format!("https://{}{}", region.topic_host(), url.path());
    (is_name && url.as_str() == whole).then_some(url)
}

fn certificate_in(answer: &HttpAnswer) -> Answer<Certificate> {
    if answer.status >= 500 {
        let log = format!("Amazon SNS: status {} for a certificate", answer.status);
        return Err(failed(codes::SERVER_BUSY, log));
    }
    let found = answer.is_success().then(|| answer.text());
    let certificate = found.and_then(|text| Certificate::from_pem(&text));
    certificate.ok_or_else(|| callback_refused("certificate"))
}

impl Certificate {
    /// Reads the first certificate of a text.
    fn from_pem(text: &str) -> Option<Self> {
        let (_, rest) = text.split_once("-----BEGIN CERTIFICATE-----")?;
        let (packed, _) = rest.split_once("-----END CERTIFICATE-----")?;
        let packed: String = packed.split_whitespace().collect();
        let bytes = STANDARD.decode(packed).ok()?;
        (!bytes.is_empty()).then_some(Self(bytes))
    }

    /// Whether the key of this certificate signed the text, with RSA over SHA-256.
    pub(crate) fn signed(&self, text: &[u8], signature: &[u8]) -> bool {
        let bytes = CertificateDer::from(self.0.as_slice());
        let Ok(certificate) = EndEntityCert::try_from(&bytes) else {
            return false;
        };
        let checked = certificate.verify_signature(RSA_PKCS1_2048_8192_SHA256, text, signature);
        checked.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::outbound::Bytes;
    use ever_pinler_test_utils::TEST_NOW;

    use super::*;

    const PEM: &str = include_str!("../fixtures/certificate.pem");

    fn region() -> Region {
        Region::find("eu-west-1").expect("a region")
    }

    #[test]
    fn only_a_certificate_of_the_region_counts() {
        let good = "https://sns.eu-west-1.amazonaws.com/SimpleNotificationService-0a1b2c.pem";
        assert_eq!(
            address(good, region())
                .map(|url| url.to_string())
                .as_deref(),
            Some(good)
        );
        for wrong in [
            "http://sns.eu-west-1.amazonaws.com/SimpleNotificationService-0a1b2c.pem",
            "https://sns.eu-west-2.amazonaws.com/SimpleNotificationService-0a1b2c.pem",
            "https://sns.eu-west-1.amazonaws.com.evil.test/SimpleNotificationService-0a1b2c.pem",
            "https://evil.test/SimpleNotificationService-0a1b2c.pem",
            "https://sns.eu-west-1.amazonaws.com@evil.test/SimpleNotificationService-0a1b2c.pem",
            "https://ada@sns.eu-west-1.amazonaws.com/SimpleNotificationService-0a1b2c.pem",
            "https://sns.eu-west-1.amazonaws.com:8443/SimpleNotificationService-0a1b2c.pem",
            "https://sns.eu-west-1.amazonaws.com/SimpleNotificationService-0a1b2c.pem?a=b",
            "https://sns.eu-west-1.amazonaws.com/SimpleNotificationService-0a1b2c.pem#a",
            "https://sns.eu-west-1.amazonaws.com/SimpleNotificationService-.pem",
            "https://sns.eu-west-1.amazonaws.com/SimpleNotificationService-a/b.pem",
            "https://sns.eu-west-1.amazonaws.com/?Action=GetTopicAttributes",
            "https://evil-bucket.s3.eu-west-1.amazonaws.com/SimpleNotificationService-0a1b2c.pem",
            "not an address",
        ] {
            assert_eq!(address(wrong, region()), None, "{wrong}");
        }
    }

    #[test]
    fn a_text_without_a_certificate_signs_nothing() {
        let good = Certificate::from_pem(PEM).expect("a certificate");
        assert!(!good.signed(b"a text", b"no signature"));
        for wrong in ["", "nothing here", "-----BEGIN CERTIFICATE-----\nMIID"] {
            assert_eq!(Certificate::from_pem(wrong), None, "{wrong}");
        }
        let other = "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----";
        let other = Certificate::from_pem(other).expect("bytes");
        assert!(!other.signed(b"", b""));
    }

    #[test]
    fn a_server_that_is_busy_refuses_no_message() {
        let answer = |status| HttpAnswer {
            status,
            url: Url::parse("https://sns.eu-west-1.amazonaws.com/").expect("an address"),
            headers: Vec::new(),
            body: Bytes(PEM.as_bytes().to_vec()),
        };
        assert!(certificate_in(&answer(200)).is_ok());
        for (status, code) in [(503, "server_busy"), (404, "callback_refused")] {
            let error = certificate_in(&answer(status)).expect_err("no certificate");
            assert_eq!(error.code, code, "{status}");
        }
    }

    #[test]
    fn a_certificate_is_kept_for_a_day_and_not_too_many_are() {
        let kept = Certificates::default();
        let certificate = Certificate(vec![1]);
        let place = |number: usize| {
            let host = region().topic_host();
            let text = format!("https://{host}/SimpleNotificationService-{number}.pem");
            Url::parse(&text).expect("an address")
        };
        kept.keep(&place(0), &certificate, TEST_NOW);
        let later = TEST_NOW + KEPT_FOR - Duration::SECOND;
        assert_eq!(kept.kept(&place(0), later), Some(certificate.clone()));
        assert_eq!(kept.kept(&place(0), TEST_NOW + KEPT_FOR), None);
        assert_eq!(kept.kept(&place(1), TEST_NOW), None);
        for number in 1..=MOST_KEPT {
            kept.keep(&place(number), &certificate, TEST_NOW);
        }
        assert_eq!(kept.list().len(), MOST_KEPT);
        assert_eq!(kept.kept(&place(0), TEST_NOW), None, "the oldest one goes");
    }
}
