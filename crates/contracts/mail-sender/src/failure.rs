// SPDX-License-Identifier: Apache-2.0
//! How a mail service says that a mail did not go out, and what the sender does about it.
//!
//! The log holds where it stopped and a number, never the words of the service: those can repeat a key or an address. A
//! person reads the service's words only when the plugin puts them into its sentence.

use ever_pinler_core::contract::CallError;

/// The stable codes.
pub mod codes {
    /// No conversation with the service came about. Nothing left.
    pub const NOT_REACHED: &str = "not_reached";
    /// The host has as much open for this workspace as it may. Nothing left, and it is no word about the service: the
    /// caller does not count it as a try, and a page shows nothing for it.
    pub const NO_PLACE: &str = "no_place";
    /// The service asked to try later.
    pub const SERVER_BUSY: &str = "server_busy";
    /// The account sends too fast or too much.
    pub const TOO_MANY_REQUESTS: &str = "too_many_requests";
    /// The mail itself cannot be sent.
    pub const MESSAGE_REFUSED: &str = "message_refused";
    /// The service refuses this address.
    pub const RECIPIENT_REFUSED: &str = "recipient_refused";
    /// The address stands on the service's own list of those it does not write to.
    pub const RECIPIENT_BLOCKED_THERE: &str = "recipient_blocked_there";
    /// The key or the login is refused.
    pub const LOGIN_REFUSED: &str = "login_refused";
    /// The service stopped the account.
    pub const ACCOUNT_STOPPED: &str = "account_stopped";
    /// The service does not send for this domain yet.
    pub const DOMAIN_NOT_VERIFIED: &str = "domain_not_verified";
    /// The account has no credit left.
    pub const OUT_OF_CREDIT: &str = "out_of_credit";
    /// The server that was named cannot be used as it is: it is inside a private network, offers no encryption, or shows
    /// a certificate nobody can check. Nothing left. The sentence for the person says which one it is, and the log says
    /// neither the server nor its answer.
    pub const SERVER_NOT_USABLE: &str = "server_not_usable";
    /// The mail may have left, and nobody knows.
    pub const OUTCOME_UNKNOWN: &str = "outcome_unknown";
    /// A request that claims to come from the service is not proven, is too old, too large or cannot be read.
    pub const CALLBACK_REFUSED: &str = "callback_refused";
}

/// What the sender does after a mail did not go out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Meaning {
    /// It tries again after a pause.
    TryAgain,
    /// It gives this mail up.
    StopThisMail,
    /// It stops this sender until a person acts. Its mails wait.
    StopThisSender,
    /// It looks the mail up, and repeats it only where that is safe.
    NotKnown,
}

/// Every code of [`MailSender::send`](crate::MailSender::send) with its meaning.
pub const MEANINGS: [(&str, Meaning); 13] = [
    (codes::NOT_REACHED, Meaning::TryAgain),
    (codes::NO_PLACE, Meaning::TryAgain),
    (codes::SERVER_BUSY, Meaning::TryAgain),
    (codes::TOO_MANY_REQUESTS, Meaning::TryAgain),
    (codes::MESSAGE_REFUSED, Meaning::StopThisMail),
    (codes::RECIPIENT_REFUSED, Meaning::StopThisMail),
    (codes::RECIPIENT_BLOCKED_THERE, Meaning::StopThisMail),
    (codes::LOGIN_REFUSED, Meaning::StopThisSender),
    (codes::ACCOUNT_STOPPED, Meaning::StopThisSender),
    (codes::DOMAIN_NOT_VERIFIED, Meaning::StopThisSender),
    (codes::OUT_OF_CREDIT, Meaning::StopThisSender),
    (codes::SERVER_NOT_USABLE, Meaning::StopThisSender),
    (codes::OUTCOME_UNKNOWN, Meaning::NotKnown),
];

/// What a code means. Nothing for a code that is not of this seam.
#[must_use]
pub fn meaning_of(code: &str) -> Option<Meaning> {
    let found = MEANINGS.iter().find(|(known, _)| *known == code);
    found.map(|(_, meaning)| *meaning)
}

/// Whether the sender also notes the address after this code, so that nobody writes to it again.
#[must_use]
pub fn notes_the_address(code: &str) -> bool {
    [codes::RECIPIENT_REFUSED, codes::RECIPIENT_BLOCKED_THERE].contains(&code)
}

/// The error of a code: its kind follows from its meaning. A code that is not of this seam gives up the mail.
#[must_use]
pub fn failed(code: &'static str, log: impl Into<String>) -> CallError {
    match meaning_of(code) {
        Some(Meaning::TryAgain) => CallError::retry(code, log),
        Some(Meaning::StopThisSender) => CallError::halt(code, log),
        Some(Meaning::StopThisMail | Meaning::NotKnown) | None => CallError::permanent(code, log),
    }
}

/// The host had no place for one more call or connection of this workspace. It asks for a minute, so the caller does not
/// stand in the same line again at once.
#[must_use]
pub fn no_place(log: impl Into<String>) -> CallError {
    failed(codes::NO_PLACE, log).wait(60)
}

/// Refuses a request that claims to come from the service. The host answers 401 and changes nothing. `log` says which
/// step failed. It never holds a secret, an address or a part of the request.
#[must_use]
pub fn callback_refused(log: &'static str) -> CallError {
    CallError::permanent(codes::CALLBACK_REFUSED, log)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_core::contract::Failure;

    use super::*;

    #[test]
    fn thirteen_codes_stand_in_four_meanings() {
        let codes: BTreeSet<&str> = MEANINGS.iter().map(|(code, _)| *code).collect();
        assert_eq!(codes.len(), 13);
        let count = |meaning| MEANINGS.iter().filter(|(_, one)| *one == meaning).count();
        let counts = [
            Meaning::TryAgain,
            Meaning::StopThisMail,
            Meaning::StopThisSender,
            Meaning::NotKnown,
        ]
        .map(count);
        assert_eq!(counts, [4, 3, 5, 1]);
        assert_eq!(meaning_of("bad_message"), None);
    }

    #[test]
    fn the_kind_of_an_error_follows_from_its_meaning() {
        let kind = |code| failed(code, "stage 550").kind;
        assert_eq!(kind(codes::SERVER_BUSY), Failure::Retry);
        assert_eq!(no_place("stage").kind, Failure::Retry);
        assert_eq!(no_place("stage").wait_seconds, Some(60));
        assert_eq!(kind(codes::RECIPIENT_REFUSED), Failure::Permanent);
        assert_eq!(kind(codes::OUT_OF_CREDIT), Failure::Halt);
        assert_eq!(kind(codes::SERVER_NOT_USABLE), Failure::Halt);
        assert_eq!(kind(codes::OUTCOME_UNKNOWN), Failure::Permanent);
        assert_eq!(callback_refused("proof").kind, Failure::Permanent);
    }

    #[test]
    fn two_codes_also_note_the_address() {
        let noted: Vec<&str> = MEANINGS
            .iter()
            .map(|(code, _)| *code)
            .filter(|code| notes_the_address(code))
            .collect();
        assert_eq!(noted, ["recipient_refused", "recipient_blocked_there"]);
    }
}
