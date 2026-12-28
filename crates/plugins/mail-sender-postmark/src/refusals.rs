// SPDX-License-Identifier: Apache-2.0
//! What the answers of Postmark mean for a mail.
//!
//! From its page of status codes and error codes, <https://postmarkapp.com/developer/api/overview>, read on 2026-12-24.
//! The numbers 400, 401 and 405 have no row there today; Postmark used them for an unproven sender and an account without
//! credit, so they are kept until a real account has shown what stands in their place.

use ever_pinler_mail_sender_api::failure::codes;
use ever_pinler_mail_service::{Refusals, Row};

const TEST_MODE: &str = "Your account at Postmark is still in test mode. Ask them to open it.";
const NO_STREAM: &str = "Postmark has no such message stream for sending. Check the names of the two streams, or leave them empty.";
const WRONG_PLACE: &str = "Postmark takes e-mails for this server only from places you listed there. Add this server to the list.";

/// The table.
pub(crate) const REFUSALS: Refusals = Refusals {
    service: "Postmark",
    rows: &[
        // The token.
        Row::word("10", codes::LOGIN_REFUSED),
        // The service itself. 503 with 100 is the announced pause, in which nothing is taken. A 503 without the number can
        // come from anything on the way, also after the mail was taken, and after any 500 the page says that the mail is
        // lost in most cases. Then nobody knows: that is the rule of the status.
        Row::word("100", codes::SERVER_BUSY).with_status(503),
        // The person who gets it.
        Row::word("406", codes::RECIPIENT_BLOCKED_THERE),
        Row::word("300", codes::RECIPIENT_REFUSED).says("'To'"),
        // The account.
        Row::word("412", codes::ACCOUNT_STOPPED).sentence(TEST_MODE),
        Row::word("413", codes::ACCOUNT_STOPPED)
            .with_status(422)
            .sentence(TEST_MODE),
        Row::word("405", codes::OUT_OF_CREDIT),
        Row::word("422", codes::LOGIN_REFUSED).with_status(422),
        Row::word("1480", codes::ACCOUNT_STOPPED).sentence(WRONG_PLACE),
        Row::word("1235", codes::LOGIN_REFUSED).sentence(NO_STREAM),
        Row::word("1236", codes::LOGIN_REFUSED).sentence(NO_STREAM),
        // The domain it comes from.
        Row::word("400", codes::DOMAIN_NOT_VERIFIED),
        Row::word("401", codes::DOMAIN_NOT_VERIFIED).with_status(422),
        Row::word("501", codes::DOMAIN_NOT_VERIFIED),
        Row::word("510", codes::DOMAIN_NOT_VERIFIED),
        // What is left with 422 is the mail itself: 300, 402, 403, 411. That is the rule of the status.
    ],
};

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use ever_pinler_mail_service::Told;

    use super::*;

    fn told(status: u16, word: &'static str, says: &'static str) -> (String, Failure) {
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
        let table = [
            (401, "10", "", "login_refused"),
            (422, "300", "Invalid 'To' address.", "recipient_refused"),
            (422, "300", "Invalid 'From' address.", "message_refused"),
            (422, "402", "", "message_refused"),
            (422, "403", "", "message_refused"),
            (422, "406", "", "recipient_blocked_there"),
            (422, "411", "", "message_refused"),
            (422, "412", "", "account_stopped"),
            (422, "413", "", "account_stopped"),
            (422, "422", "", "login_refused"),
            (422, "1235", "", "login_refused"),
            (422, "1480", "", "account_stopped"),
            (413, "", "", "message_refused"),
            (429, "", "", "too_many_requests"),
            (503, "100", "", "server_busy"),
        ];
        for (status, word, says, code) in table {
            assert_eq!(told(status, word, says).0, code, "{status} {word} {says}");
        }
    }

    #[test]
    fn an_error_of_the_service_is_never_a_reason_to_send_again() {
        for (status, word) in [
            (500, "100"),
            (500, "101"),
            (500, ""),
            (502, ""),
            (503, ""),
            (504, ""),
        ] {
            let (code, kind) = told(status, word, "");
            assert_eq!(code, "outcome_unknown", "{status} {word}");
            assert_eq!(kind, Failure::Permanent);
        }
    }
}
