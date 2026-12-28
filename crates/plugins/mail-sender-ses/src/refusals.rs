// SPDX-License-Identifier: Apache-2.0
//! What the answers of Amazon SES mean for a mail.
//!
//! From three of its pages, read on 2026-12-24: the errors of `SendEmail`
//! (<https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_SendEmail.html>), the ones every call can have
//! (<https://docs.aws.amazon.com/ses/latest/APIReference-V2/CommonErrors.html>) and the sentences behind them
//! (<https://docs.aws.amazon.com/ses/latest/dg/troubleshoot-error-messages.html>).
//!
//! The last one says that a server error or a timeout can come after the mail was taken, and that a second try can make a
//! second mail. So no 5xx stands here, not even 503: the rule of the status makes each of them "not known".

use ever_pinler_mail_sender_api::failure::codes;
use ever_pinler_mail_service::{Refusals, Row};

const NO_RIGHT: &str = "This key may not send at Amazon SES. Give its user the rights ses:SendEmail and ses:SendRawEmail.";
const CLOCK: &str = "Amazon refused the call, because the clock of this server is wrong. Set it right and check the account again.";
const NO_SET: &str = "Amazon SES has no configuration set of this name in this region. Look at its name and save it again.";
const PAUSED: &str = "Sending is paused at Amazon SES, for your account or for this configuration set. Switch it on again there.";
/// What a person reads whose account may write to its own addresses only.
pub(crate) const SANDBOX: &str = "Your account at Amazon SES is still in the sandbox and writes only to addresses you verified there. Ask Amazon for production access.";

/// The table.
pub(crate) const REFUSALS: Refusals = Refusals {
    service: "Amazon SES",
    rows: &[
        // The account.
        Row::word("AccountSuspendedException", codes::ACCOUNT_STOPPED),
        Row::word("SendingPausedException", codes::ACCOUNT_STOPPED).sentence(PAUSED),
        Row::word("", codes::ACCOUNT_STOPPED)
            .says("Account is paused")
            .sentence(PAUSED),
        // The sender.
        Row::word(
            "MailFromDomainNotVerifiedException",
            codes::DOMAIN_NOT_VERIFIED,
        ),
        Row::word("MessageRejected", codes::DOMAIN_NOT_VERIFIED).says("is not verified"),
        // The person who gets it.
        Row::word("", codes::RECIPIENT_REFUSED).says("non-ASCII characters in the email address"),
        // The pace and the quota of the day. The names differ between the pages.
        Row::word("TooManyRequestsException", codes::TOO_MANY_REQUESTS),
        Row::word("LimitExceededException", codes::TOO_MANY_REQUESTS),
        Row::word("ThrottlingException", codes::TOO_MANY_REQUESTS),
        Row::word("Throttling", codes::TOO_MANY_REQUESTS),
        // The key.
        Row::word("AccessDeniedException", codes::LOGIN_REFUSED).sentence(NO_RIGHT),
        Row::word("RequestExpired", codes::LOGIN_REFUSED).sentence(CLOCK),
        Row::status(401, codes::LOGIN_REFUSED),
        Row::status(403, codes::LOGIN_REFUSED),
        // The one thing a mail names that may not be there. The person who looks after the account can mend it.
        Row::word("NotFoundException", codes::LOGIN_REFUSED).sentence(NO_SET),
        // A connection that broke while the call was under way. The page gives it a 400, and says nothing of the mail.
        Row::word("RequestAbortedException", codes::OUTCOME_UNKNOWN),
        // What is left with a 4xx is the mail itself.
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
        let not_verified = "Email address is not verified. The following identities failed";
        let not_ascii = "There are non-ASCII characters in the email address";
        let table = [
            (400, "AccountSuspendedException", "", "account_stopped"),
            (400, "SendingPausedException", "", "account_stopped"),
            (
                400,
                "MessageRejected",
                "Account is paused",
                "account_stopped",
            ),
            (
                400,
                "MailFromDomainNotVerifiedException",
                "",
                "domain_not_verified",
            ),
            (400, "MessageRejected", not_verified, "domain_not_verified"),
            (400, "MessageRejected", "other", "message_refused"),
            (400, "BadRequestException", not_ascii, "recipient_refused"),
            (400, "BadRequestException", "", "message_refused"),
            (400, "ValidationError", "", "message_refused"),
            (413, "", "", "message_refused"),
            (429, "TooManyRequestsException", "", "too_many_requests"),
            (400, "LimitExceededException", "", "too_many_requests"),
            (400, "ThrottlingException", "", "too_many_requests"),
            (400, "Throttling", "", "too_many_requests"),
            (403, "AccessDeniedException", "", "login_refused"),
            (403, "UnrecognizedClientException", "", "login_refused"),
            (403, "IncompleteSignature", "", "login_refused"),
            (401, "NotAuthorized", "", "login_refused"),
            (400, "RequestExpired", "", "login_refused"),
            (404, "NotFoundException", "", "login_refused"),
        ];
        for (status, word, says, code) in table {
            assert_eq!(error(status, word, says).0, code, "{status} {word} {says}");
        }
    }

    #[test]
    fn what_may_have_left_is_not_known() {
        for (status, word) in [
            (400, "RequestAbortedException"),
            (408, "RequestTimeoutException"),
            (500, "InternalFailure"),
            (502, ""),
            (503, "ServiceUnavailable"),
            (504, ""),
        ] {
            let expected = ("outcome_unknown".to_owned(), Failure::Permanent);
            assert_eq!(error(status, word, ""), expected, "{status} {word}");
        }
    }
}
