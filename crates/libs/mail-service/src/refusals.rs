// SPDX-License-Identifier: Apache-2.0
//! The table of a service: what each of its answers means for a mail.

use ever_pinler_core::contract::CallError;
use ever_pinler_mail_sender_api::failure::{Meaning, codes, failed, meaning_of};

/// One line of the table. What it leaves open fits everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    status: Option<u16>,
    word: &'static str,
    says: &'static str,
    code: &'static str,
    sentence: Option<&'static str>,
}

impl Row {
    /// What the word or the number means that the service gives a failure.
    #[must_use]
    pub const fn word(word: &'static str, code: &'static str) -> Self {
        Self {
            status: None,
            word,
            says: "",
            code,
            sentence: None,
        }
    }

    /// What a status means, whatever stands beside it.
    #[must_use]
    pub const fn status(status: u16, code: &'static str) -> Self {
        Self::word("", code).with_status(status)
    }

    /// Only with this status.
    #[must_use]
    pub const fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// Only when the service's sentence holds these words, for one that gives several failures the same name.
    #[must_use]
    pub const fn says(mut self, words: &'static str) -> Self {
        self.says = words;
        self
    }

    /// What the person reads instead of the sentence every service has for this code.
    #[must_use]
    pub const fn sentence(mut self, sentence: &'static str) -> Self {
        self.sentence = Some(sentence);
        self
    }

    fn fits(&self, told: &Told<'_>) -> bool {
        let has_status = self.status.is_none_or(|status| status == told.status);
        let has_word = self.word.is_empty() || self.word == told.word;
        has_status && has_word && told.says.contains(self.says)
    }
}

/// What a service told instead of taking the mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Told<'a> {
    /// The status of the answer.
    pub status: u16,
    /// The number or the name of the failure, as the service writes it.
    pub word: &'a str,
    /// Its sentence. It is compared and never kept, because it can repeat an address or a key.
    pub says: &'a str,
    /// How many seconds it asks to wait.
    pub wait: Option<u64>,
}

/// How one service refuses.
#[derive(Debug, Clone, Copy)]
pub struct Refusals {
    /// Its name, as a person reads it.
    pub service: &'static str,
    /// Its table. The first row that fits counts.
    pub rows: &'static [Row],
}

impl Refusals {
    /// The error of an answer that is no yes.
    ///
    /// An answer the table does not know is read by its status. It gives a mail up only when the service itself said
    /// something: a page of whatever stands between us and the service says nothing about the mail.
    #[must_use]
    pub fn error(&self, told: &Told<'_>) -> CallError {
        let row = self.rows.iter().find(|row| row.fits(told));
        let code = row.map_or_else(|| code_of(told), |row| row.code);
        let error = failed(code, self.log(told));
        let may_wait = meaning_of(code) == Some(Meaning::TryAgain);
        let error = match told.wait.filter(|_| may_wait) {
            Some(seconds) => error.wait(seconds),
            None => error,
        };
        let own = row.and_then(|row| row.sentence).map(str::to_owned);
        match own.or_else(|| self.sentence_for(code)) {
            Some(sentence) => error.person(sentence),
            None => error,
        }
    }

    /// The error of a question that changes nothing there, such as a search. It leaves no mail open, so what nobody knows
    /// is a service that is busy: asking again is always safe.
    #[must_use]
    pub fn unread(&self, told: &Told<'_>) -> CallError {
        let error = self.error(told);
        if error.code != codes::OUTCOME_UNKNOWN {
            return error;
        }
        let busy = failed(codes::SERVER_BUSY, error.log);
        match told.wait {
            Some(seconds) => busy.wait(seconds),
            None => busy,
        }
    }

    fn log(&self, told: &Told<'_>) -> String {
        let (service, status) = (self.service, told.status);
        if is_name(told.word) {
            return format!("{service}: status {status}, {}", told.word);
        }
        format!("{service}: status {status}")
    }

    fn sentence_for(&self, code: &str) -> Option<String> {
        let service = self.service;
        match code {
            codes::LOGIN_REFUSED => Some(format!(
                "{service} refused the sign-in. Check the key and save it again."
            )),
            codes::ACCOUNT_STOPPED => Some(format!(
                "{service} does not let this account send. Ask them why."
            )),
            codes::DOMAIN_NOT_VERIFIED => Some(format!(
                "{service} does not send for this domain yet. Look at its records and check them again."
            )),
            codes::OUT_OF_CREDIT => Some(format!(
                "The plan of your account at {service} is used up. Mails go out again when it has room."
            )),
            _ => None,
        }
    }
}

/// What an answer means that stands in no table.
fn code_of(told: &Told<'_>) -> &'static str {
    let is_of_the_service = !told.word.is_empty() || !told.says.is_empty();
    // 408 stays open: the service waited for the rest of a call that had begun.
    let is_refused = is_of_the_service && told.status != 408;
    match told.status {
        401 => codes::LOGIN_REFUSED,
        // The account, or the call itself, which is the same one for every mail. So the sender stops, and not one mail
        // after the other is given up.
        402..=405 | 407 | 410 => codes::ACCOUNT_STOPPED,
        // Both say that nobody looked at the call (RFC 9110, 15.5.20, and RFC 8470, 5.2).
        421 | 425 => codes::SERVER_BUSY,
        429 => codes::TOO_MANY_REQUESTS,
        // The first one that counts the bytes refuses it, and that need not be the service.
        413 => codes::MESSAGE_REFUSED,
        400..=499 if is_refused => codes::MESSAGE_REFUSED,
        _ => codes::OUTCOME_UNKNOWN,
    }
}

/// Whether a word is the number or the name of a failure, and nothing that could be a key or an address.
fn is_name(word: &str) -> bool {
    let is_number = word.len() <= 5 && word.bytes().all(|byte| byte.is_ascii_digit());
    let is_word = |byte: u8| byte.is_ascii_alphabetic() || byte == b'_';
    let is_text = word.len() <= 48 && word.bytes().all(is_word);
    !word.is_empty() && (is_number || is_text)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;

    use super::*;

    const ACME: Refusals = Refusals {
        service: "Acme",
        rows: &[
            Row::word("406", codes::RECIPIENT_BLOCKED_THERE),
            Row::word("invalid", codes::ACCOUNT_STOPPED)
                .says("test mail")
                .sentence("Your account at Acme is still in test mode."),
            Row::word("invalid", codes::DOMAIN_NOT_VERIFIED).with_status(403),
            Row::word("pause", codes::SERVER_BUSY).with_status(503),
        ],
    };

    fn told<'a>(status: u16, word: &'a str, says: &'a str) -> Told<'a> {
        Told {
            status,
            word,
            says,
            wait: Some(30),
        }
    }

    fn code(told: &Told<'_>) -> String {
        ACME.error(told).code.into_owned()
    }

    #[test]
    fn the_first_row_that_fits_counts() {
        assert_eq!(code(&told(422, "406", "")), "recipient_blocked_there");
        let test_mode = ACME.error(&told(403, "invalid", "Only a test mail to yourself"));
        assert_eq!(test_mode.code, "account_stopped");
        let sentence = test_mode.person.as_deref();
        assert_eq!(
            sentence,
            Some("Your account at Acme is still in test mode.")
        );
        assert_eq!(code(&told(403, "invalid", "other")), "domain_not_verified");
        assert_eq!(code(&told(400, "invalid", "other")), "message_refused");
        assert_eq!(code(&told(503, "pause", "")), "server_busy");
    }

    #[test]
    fn an_answer_nobody_foresaw_is_read_by_its_status() {
        for (status, expected) in [
            (200, "outcome_unknown"),
            (302, "outcome_unknown"),
            (400, "message_refused"),
            (401, "login_refused"),
            (403, "account_stopped"),
            (404, "account_stopped"),
            (405, "account_stopped"),
            (408, "outcome_unknown"),
            (413, "message_refused"),
            (421, "server_busy"),
            (422, "message_refused"),
            (425, "server_busy"),
            (429, "too_many_requests"),
            (500, "outcome_unknown"),
            (503, "outcome_unknown"),
        ] {
            assert_eq!(code(&told(status, "", "no")), expected, "{status}");
        }
    }

    #[test]
    fn a_page_of_somebody_on_the_way_gives_no_mail_up() {
        for status in [400, 406, 409, 422, 431, 451] {
            assert_eq!(code(&told(status, "other", "")), "message_refused");
            assert_eq!(code(&told(status, "", "")), "outcome_unknown", "{status}");
        }
        assert_eq!(code(&told(413, "", "")), "message_refused");
    }

    #[test]
    fn only_a_pause_is_waited_for_and_every_stop_has_its_sentence() {
        assert_eq!(ACME.error(&told(429, "", "")).wait_seconds, Some(30));
        assert_eq!(ACME.error(&told(500, "", "")).wait_seconds, None);
        for status in [401, 403] {
            let error = ACME.error(&told(status, "", ""));
            assert_eq!(error.kind, Failure::Halt);
            assert!(error.person.is_some_and(|text| text.starts_with("Acme ")));
        }
        assert_eq!(ACME.error(&told(422, "", "")).person, None);
    }

    #[test]
    fn a_question_without_an_answer_is_asked_again() {
        let error = ACME.unread(&told(500, "", ""));
        assert_eq!((&*error.code, error.kind), ("server_busy", Failure::Retry));
        assert_eq!(error.wait_seconds, Some(30));
        assert_eq!(error.log, "Acme: status 500");
        assert_eq!(ACME.unread(&told(401, "", "")).code, "login_refused");
    }

    #[test]
    fn a_log_names_the_failure_and_never_what_could_be_a_secret() {
        let log = |word| ACME.error(&told(422, word, "ada@example.com")).log;
        assert_eq!(log("406"), "Acme: status 422, 406");
        assert_eq!(
            log("validation_error"),
            "Acme: status 422, validation_error"
        );
        for hidden in ["ada@example.com", "re_4kFz81", "123456", "a b", ""] {
            assert_eq!(log(hidden), "Acme: status 422", "{hidden}");
        }
    }
}
