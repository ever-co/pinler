// SPDX-License-Identifier: Apache-2.0
//! What the answers of SendGrid mean for a mail.
//!
//! From its pages of answers and of errors, read on 2026-12-24:
//! <https://www.twilio.com/docs/sendgrid/api-reference/how-to-use-the-sendgrid-v3-api/responses>,
//! <https://www.twilio.com/docs/sendgrid/api-reference/mail-send/errors> and
//! <https://support.sendgrid.com/hc/en-us/articles/18322114821403-4XX-API-Errors-and-Troubleshooting-Suggestions>.
//! SendGrid gives a failure no name, so the part of the mail stands as the word, and the sentence is compared in small
//! letters.

use ever_pinler_mail_sender_api::failure::codes;
use ever_pinler_mail_service::{Refusals, Row};

/// What a person reads whose key has no right to send.
pub(crate) const NO_RIGHT: &str =
    "This key may not send. Make one with access to Mail Send at SendGrid and save it here.";
const NOT_FROM_HERE: &str = "Your account at SendGrid takes calls only from addresses on its list. Add the one of this server there.";

/// The table.
pub(crate) const REFUSALS: Refusals = Refusals {
    service: "SendGrid",
    rows: &[
        // The account. It has the status of a wrong key too, so the sentence tells them apart.
        Row::status(401, codes::OUT_OF_CREDIT).says("maximum credits exceeded"),
        Row::status(401, codes::ACCOUNT_STOPPED).says("account disabled"),
        Row::status(401, codes::LOGIN_REFUSED)
            .says("not whitelisted")
            .sentence(NOT_FROM_HERE),
        // The key. Every other 401 is one that is wrong: that is the rule of the status.
        Row::status(403, codes::LOGIN_REFUSED)
            .says("access forbidden")
            .sentence(NO_RIGHT),
        // The domain.
        Row::status(403, codes::DOMAIN_NOT_VERIFIED).says("verified sender identity"),
        // The person who gets it.
        Row::word("to", codes::RECIPIENT_REFUSED).with_status(400),
        // What is left with 403 is an account that was stopped for a while, and with 400, 406 and 413 the mail itself.
        // After a 5xx nobody knows. All of that are the rules of the status.
    ],
};

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use ever_pinler_mail_service::Told;

    use super::*;

    fn error(status: u16, word: &'static str, says: &'static str) -> (String, Failure) {
        let told = Told {
            status,
            word,
            says,
            wait: None,
        };
        let error = REFUSALS.error(&told);
        (error.code.into_owned(), error.kind)
    }

    #[test]
    fn each_answer_of_the_pages_has_its_code() {
        let expired = "the provided authorization grant is invalid, expired, or revoked";
        let identity = "the from address does not match a verified sender identity.";
        let not_listed = "the requestor's ip address is not whitelisted";
        for (status, word, says, code) in [
            (
                400,
                "to",
                "does not contain a valid address.",
                "recipient_refused",
            ),
            (
                400,
                "from",
                "does not contain a valid address.",
                "message_refused",
            ),
            (400, "", "bad request", "message_refused"),
            (401, "", expired, "login_refused"),
            (401, "", not_listed, "login_refused"),
            (401, "", "maximum credits exceeded", "out_of_credit"),
            (401, "", "account disabled", "account_stopped"),
            (403, "", "access forbidden", "login_refused"),
            (403, "from", identity, "domain_not_verified"),
            (403, "", "too many bad requests", "account_stopped"),
            (406, "", "not acceptable", "message_refused"),
            (400, "", "", "outcome_unknown"),
            (413, "", "payload too large", "message_refused"),
            (429, "", "too many requests", "too_many_requests"),
        ] {
            assert_eq!(error(status, word, says).0, code, "{status} {word} {says}");
        }
    }

    #[test]
    fn what_may_have_left_is_not_known() {
        for status in [408, 500, 502, 503, 504] {
            let expected = ("outcome_unknown".to_owned(), Failure::Permanent);
            assert_eq!(error(status, "", ""), expected, "{status}");
        }
    }
}
