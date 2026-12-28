// SPDX-License-Identifier: Apache-2.0
//! How a call to Amazon is signed, version 4 with one region
//! (<https://docs.aws.amazon.com/IAM/latest/UserGuide/reference_sigv-create-signed-request.html>).
//!
//! The secret signs and never travels. The plugin makes calls without a query, and with paths of letters, digits and the
//! signs `-._~/`, so nothing in a path has to be written another way.

use std::fmt::Write as _;

use ever_pinler_mail_service::hmac_sha256;
use sha2::{Digest as _, Sha256};
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use time::{OffsetDateTime, UtcOffset};

const KIND: &str = "AWS4-HMAC-SHA256";
const STAMP: &[BorrowedFormatItem<'_>] =
    format_description!("[year][month][day]T[hour][minute][second]Z");

/// Whose call it is, and where it goes.
pub(crate) struct Signer<'a> {
    pub(crate) key_id: &'a str,
    pub(crate) secret: &'a str,
    pub(crate) region: &'a str,
    pub(crate) service: &'a str,
}

/// The parts of a call that are signed.
pub(crate) struct Unsigned<'a> {
    pub(crate) method: &'a str,
    pub(crate) host: &'a str,
    pub(crate) path: &'a str,
    pub(crate) content_type: Option<&'a str>,
    pub(crate) body: &'a [u8],
}

/// The values of the two headers a signed call brings.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Signed {
    /// `x-amz-date`
    pub(crate) date: String,
    /// `authorization`
    pub(crate) authorization: String,
}

impl Signer<'_> {
    /// Signs a call. None for a secret nothing can be signed with.
    pub(crate) fn sign(&self, call: &Unsigned<'_>, now: OffsetDateTime) -> Option<Signed> {
        let date = now.to_offset(UtcOffset::UTC).format(STAMP).ok()?;
        let day = date.get(..8)?;
        let scope = format!("{day}/{}/{}/aws4_request", self.region, self.service);
        let headers = call.headers(&date);
        let names: Vec<&str> = headers.iter().map(|(name, _)| *name).collect();
        let names = names.join(";");
        let asked = hex(&Sha256::digest(call.written(&headers, &names)));
        let text = format!("{KIND}\n{date}\n{scope}\n{asked}");
        let signature = hex(&hmac_sha256(&self.key_of(day)?, &[text.as_bytes()])?);
        let authorization = format!(
            "{KIND} Credential={}/{scope}, SignedHeaders={names}, Signature={signature}",
            self.key_id
        );
        Some(Signed {
            date,
            authorization,
        })
    }

    /// The key of one day, one region and one service.
    fn key_of(&self, day: &str) -> Option<[u8; 32]> {
        let begin = format!("AWS4{}", self.secret);
        let of_the_day = hmac_sha256(begin.as_bytes(), &[day.as_bytes()])?;
        let of_the_region = hmac_sha256(&of_the_day, &[self.region.as_bytes()])?;
        let of_the_service = hmac_sha256(&of_the_region, &[self.service.as_bytes()])?;
        hmac_sha256(&of_the_service, &[b"aws4_request"])
    }
}

impl<'a> Unsigned<'a> {
    /// The headers that are signed, in the order of their names.
    fn headers(&self, date: &'a str) -> Vec<(&'static str, &'a str)> {
        let kind = self.content_type.map(|kind| ("content-type", kind));
        let always = [("host", self.host), ("x-amz-date", date)];
        kind.into_iter().chain(always).collect()
    }

    /// The call in the form whose hash is signed. The empty line in the place of the query says there is none.
    fn written(&self, headers: &[(&str, &str)], names: &str) -> String {
        let lines = headers
            .iter()
            .map(|(name, value)| format!("{name}:{value}"));
        let headers = lines.collect::<Vec<_>>().join("\n");
        let body = hex(&Sha256::digest(self.body));
        let (method, path) = (self.method, self.path);
        format!("{method}\n{path}\n\n{headers}\n\n{names}\n{body}")
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing into a text never fails.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2015-08-30 12:36 UTC);

    /// The made-up account of Amazon's own examples.
    fn signer<'a>(region: &'a str, service: &'a str) -> Signer<'a> {
        Signer {
            key_id: "AKIDEXAMPLE",
            secret: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
            region,
            service,
        }
    }

    fn call(method: &'static str, content_type: Option<&'static str>) -> Unsigned<'static> {
        Unsigned {
            method,
            host: "example.amazonaws.com",
            path: "/",
            content_type,
            body: b"",
        }
    }

    /// The cases `get-vanilla`, `post-vanilla` and `post-x-www-form-urlencoded` of the test suite of version 4.
    #[test]
    fn the_signatures_are_the_ones_of_the_public_test_suite() {
        let form = Unsigned {
            body: b"Param1=value1",
            ..call("POST", Some("application/x-www-form-urlencoded"))
        };
        for (call, names, signature) in [
            (
                call("GET", None),
                "host;x-amz-date",
                "5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31",
            ),
            (
                call("POST", None),
                "host;x-amz-date",
                "5da7c1a2acd57cee7505fc6676e4e544621c30862966e37dddb68e92efbe5d6b",
            ),
            (
                form,
                "content-type;host;x-amz-date",
                "ff11897932ad3f4e8b18135d722051e5ac45fc38421b1da7b9d196a0fe09473a",
            ),
        ] {
            let signed = signer("us-east-1", "service").sign(&call, NOW);
            let signed = signed.expect("a signature");
            assert_eq!(signed.date, "20150830T123600Z");
            let expected = format!(
                "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, \
                 SignedHeaders={names}, Signature={signature}"
            );
            assert_eq!(signed.authorization, expected);
        }
    }

    #[test]
    fn a_signature_is_for_one_region_and_one_moment_of_utc() {
        let sign = |region, now| {
            let signed = signer(region, "ses").sign(&call("GET", None), now);
            signed.expect("a signature")
        };
        let elsewhere = datetime!(2015-08-30 14:36 +2);
        assert_eq!(sign("eu-west-1", NOW), sign("eu-west-1", elsewhere));
        assert_ne!(sign("eu-west-1", NOW), sign("eu-west-2", NOW));
    }
}
