// SPDX-License-Identifier: Apache-2.0
//! What the answers of Resend mean for a mail.
//!
//! From its page of errors, <https://resend.com/docs/api-reference/errors>, read on 2026-12-24. Several failures share the
//! name `validation_error`, so there the sentence tells them apart.

use ever_pinler_mail_sender_api::failure::codes;
use ever_pinler_mail_service::{Refusals, Row};

const TEST_MODE: &str = "Your account at Resend still sends to your own address only. Verify a domain there to write to others.";
const KEY_OFF: &str = "This key is switched off at Resend. Make a new one there and save it here.";

/// The table.
pub(crate) const REFUSALS: Refusals = Refusals {
    service: "Resend",
    rows: &[
        // The key.
        Row::word("missing_api_key", codes::LOGIN_REFUSED),
        Row::word("invalid_api_key", codes::LOGIN_REFUSED),
        Row::word("validation_error", codes::LOGIN_REFUSED).says("API key is invalid"),
        Row::word("restricted_api_key", codes::LOGIN_REFUSED).sentence(KEY_OFF),
        Row::word("suspended_api_key", codes::ACCOUNT_STOPPED),
        // Its sentence sends a person to the support of Resend, so the mails wait for them.
        Row::word("security_error", codes::ACCOUNT_STOPPED),
        // The account and its domain. The name of the domain stands in the sentence, so only its end is compared.
        Row::word("validation_error", codes::ACCOUNT_STOPPED)
            .says("testing emails")
            .sentence(TEST_MODE),
        Row::word("validation_error", codes::DOMAIN_NOT_VERIFIED).says("domain is not verified"),
        // The plan. The quota of a day opens again by itself, the one of a month does not soon enough.
        Row::word("monthly_quota_exceeded", codes::OUT_OF_CREDIT),
        Row::word("daily_quota_exceeded", codes::TOO_MANY_REQUESTS),
        Row::word("rate_limit_exceeded", codes::TOO_MANY_REQUESTS),
        // The person who gets it.
        Row::word("validation_error", codes::RECIPIENT_REFUSED).says("`to`"),
        // The same key again: while the first call still runs, or with another text. Either way there may be a mail with
        // this key, so it is not refused, it is not known.
        Row::word("concurrent_idempotent_requests", codes::OUTCOME_UNKNOWN),
        Row::word("invalid_idempotent_request", codes::OUTCOME_UNKNOWN),
        Row::word("invalid_idempotency_key", codes::MESSAGE_REFUSED),
        // The service itself. A 503 without this name can come from anything on the way, also after the mail was taken.
        Row::word("service_unavailable", codes::SERVER_BUSY).with_status(503),
        // A sender that is no address is the fault of the mail, whatever the status.
        Row::word("invalid_from_address", codes::MESSAGE_REFUSED),
        // What is left with 403 is the account: a name nobody foresaw stops the sender, so that not one mail after the
        // other is given up. With 400, 409 and 422 it is the mail itself, and after a 500 nobody knows. All of that are the
        // rules of the status.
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
    fn each_answer_of_the_page_has_its_code() {
        let general = "validation_error";
        let table = [
            (401, "missing_api_key", "", "login_refused"),
            (400, general, "API key is invalid", "login_refused"),
            (
                403,
                "restricted_api_key",
                "API key is not active",
                "login_refused",
            ),
            (403, "suspended_api_key", "", "account_stopped"),
            (
                403,
                general,
                "You can only send testing emails to yourself",
                "account_stopped",
            ),
            (
                403,
                general,
                "The example.com domain is not verified.",
                "domain_not_verified",
            ),
            (422, general, "Invalid `to` field.", "recipient_refused"),
            (422, general, "Invalid `from` field.", "message_refused"),
            (422, "missing_required_field", "", "message_refused"),
            (403, "invalid_from_address", "", "message_refused"),
            (400, "invalid_idempotency_key", "", "message_refused"),
            (403, "a_new_name", "", "account_stopped"),
            (403, general, "Something new.", "account_stopped"),
            (451, "security_error", "", "account_stopped"),
            (429, "rate_limit_exceeded", "", "too_many_requests"),
            (429, "daily_quota_exceeded", "", "too_many_requests"),
            (429, "monthly_quota_exceeded", "", "out_of_credit"),
            (503, "service_unavailable", "", "server_busy"),
        ];
        for (status, word, says, code) in table {
            assert_eq!(error(status, word, says).0, code, "{status} {word} {says}");
        }
    }

    #[test]
    fn what_may_have_left_is_not_known() {
        for (status, word) in [
            (409, "concurrent_idempotent_requests"),
            (409, "invalid_idempotent_request"),
            (500, "application_error"),
            (502, ""),
            (503, ""),
        ] {
            let expected = ("outcome_unknown".to_owned(), Failure::Permanent);
            assert_eq!(error(status, word, ""), expected, "{status} {word}");
        }
    }
}
