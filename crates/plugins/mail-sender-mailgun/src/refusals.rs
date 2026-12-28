// SPDX-License-Identifier: Apache-2.0
//! What the answers of Mailgun mean for a mail.
//!
//! From its page of status codes, read on 2026-12-24:
//! <https://documentation.mailgun.com/docs/mailgun/api-reference/api-overview>, and for a wrong address from
//! <https://documentation.mailgun.com/docs/mailgun/user-manual/sending-messages/send-http>.
//! Mailgun gives a failure no name, only a status and a sentence. The sentence is compared in small letters and without
//! quotes.

use ever_pinler_mail_sender_api::failure::codes;
use ever_pinler_mail_service::{Refusals, Row};

/// What a person reads whose domain is not there.
pub(crate) const NOT_THERE: &str = "Mailgun does not know this domain in this region. Compare the domain and the region with your account there.";
const TEST_DOMAIN: &str = "This is a test domain of Mailgun, which sends only to people on its list. Add your own domain there and write it here.";
const NO_RIGHT: &str = "This key may not send for this domain. Make a sending key for the domain at Mailgun and save it here.";

/// The table.
pub(crate) const REFUSALS: Refusals = Refusals {
    service: "Mailgun",
    rows: &[
        // The person who gets it.
        Row::status(400, codes::RECIPIENT_REFUSED).says("to parameter is not a valid address"),
        // The limit of recipients has a status of its own.
        Row::status(420, codes::TOO_MANY_REQUESTS),
        // The domain.
        Row::status(403, codes::DOMAIN_NOT_VERIFIED)
            .says("authorized recipients")
            .sentence(TEST_DOMAIN),
        Row::status(404, codes::DOMAIN_NOT_VERIFIED).sentence(NOT_THERE),
        // The account, then the key.
        Row::status(403, codes::ACCOUNT_STOPPED).says("not allowed to send"),
        Row::status(403, codes::LOGIN_REFUSED).sentence(NO_RIGHT),
        // What is left with 400 and 413 is the mail itself, 401 a wrong key, 429 a limit, and after a 5xx nobody knows.
        // All of that are the rules of the status.
    ],
};

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use ever_pinler_mail_service::Told;

    use super::*;

    fn error(status: u16, says: &'static str) -> (String, Failure) {
        let told = Told {
            status,
            word: "",
            says,
            wait: None,
        };
        let error = REFUSALS.error(&told);
        (error.code.into_owned(), error.kind)
    }

    #[test]
    fn each_answer_of_the_pages_has_its_code() {
        let listed = "please add the address to authorized recipients";
        let stopped = "domain news.example.com is not allowed to send: disabled";
        for (status, says, code) in [
            (
                400,
                "to parameter is not a valid address",
                "recipient_refused",
            ),
            (
                400,
                "from parameter is not a valid address",
                "message_refused",
            ),
            (400, "", "outcome_unknown"),
            (401, "", "login_refused"),
            (403, listed, "domain_not_verified"),
            (403, stopped, "account_stopped"),
            (403, "", "login_refused"),
            (404, "", "domain_not_verified"),
            (413, "", "message_refused"),
            (420, "", "too_many_requests"),
            (429, "", "too_many_requests"),
        ] {
            assert_eq!(error(status, says).0, code, "{status} {says}");
        }
    }

    #[test]
    fn what_may_have_left_is_not_known() {
        for status in [408, 500, 502, 503, 504] {
            let expected = ("outcome_unknown".to_owned(), Failure::Permanent);
            assert_eq!(error(status, ""), expected, "{status}");
        }
    }
}
