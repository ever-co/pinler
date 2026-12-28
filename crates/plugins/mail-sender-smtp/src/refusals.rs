// SPDX-License-Identifier: Apache-2.0
//! What the answers of a mail server mean for a mail.
//!
//! The first digit is the rule (RFC 5321): 4 is a no for now, 5 a no for good. What a no is about follows from the step it
//! came at. The rows below are the answers that say more than that:
//!
//! - RFC 3463 for the numbers of the reasons, RFC 4954 for the sign-in;
//! - Google's page <https://knowledge.workspace.google.com/admin/support/troubleshooting/gmail-smtp-errors-and-codes>;
//! - Microsoft's page
//!   <https://learn.microsoft.com/en-us/troubleshoot/exchange/email-delivery/fix-issues-with-printers-scanners-and-lob-applications-that-send-email-using-off>.
//!
//! Both pages read on 2026-12-24.

use ever_pinler_core::contract::CallError;
use ever_pinler_mail_sender_api::failure::{codes, failed, no_place};
use ever_pinler_plugin_api::outbound::Reason;
use ever_pinler_smtp_talk::{Reply, Step, Trouble};

/// One line of the table. What it leaves open fits everything.
struct Row {
    /// Only at these steps.
    steps: &'static [Step],
    /// Only with this number.
    number: Option<u16>,
    /// Only with one of these reasons.
    reasons: &'static [&'static str],
    code: &'static str,
}

const ROWS: [Row; 7] = [
    // Google: an unusual rate, and the most mails of a day.
    Row {
        steps: &[],
        number: None,
        reasons: &["4.7.28", "5.4.5"],
        code: codes::TOO_MANY_REQUESTS,
    },
    // RFC 4954: the server wants a sign-in first, and we had one.
    Row {
        steps: &[],
        number: Some(530),
        reasons: &[],
        code: codes::LOGIN_REFUSED,
    },
    // Microsoft: this mailbox sent what looked like spam and may not send any more. It says so after the text.
    Row {
        steps: &[Step::Text, Step::End],
        number: None,
        reasons: &["5.1.8"],
        code: codes::ACCOUNT_STOPPED,
    },
    // RFC 3463: the address of the sender is wrong, or its domain is not found. Many servers say it at the recipient.
    Row {
        steps: &[Step::Recipient],
        number: None,
        reasons: &["5.1.7", "5.1.8"],
        code: codes::DOMAIN_NOT_VERIFIED,
    },
    // Microsoft: this user may not send as this address. It says so at the end of the mail.
    Row {
        steps: &[],
        number: None,
        reasons: &["5.7.60"],
        code: codes::DOMAIN_NOT_VERIFIED,
    },
    // The size of the mail, which some servers already look at with the sender.
    Row {
        steps: &[Step::Sender],
        number: Some(552),
        reasons: &[],
        code: codes::MESSAGE_REFUSED,
    },
    // RFC 3463: there is no such mailbox, no such domain, or the address has a wrong form, or the mailbox moved. Only a
    // no with such a reason is about the address, and only after it nobody writes there again. A plain 550 can as well
    // mean that the server hands no mail on.
    Row {
        steps: &[Step::Recipient, Step::Text, Step::End],
        number: None,
        reasons: &["5.1.1", "5.1.2", "5.1.3", "5.1.6", "5.1.10"],
        code: codes::RECIPIENT_REFUSED,
    },
];

impl Row {
    fn fits(&self, step: Step, reply: &Reply) -> bool {
        let reason = reply.reason.as_deref().unwrap_or_default();
        let has_step = self.steps.is_empty() || self.steps.contains(&step);
        let has_number = self.number.is_none_or(|number| number == reply.code);
        let has_reason = self.reasons.is_empty() || self.reasons.contains(&reason);
        has_step && has_number && has_reason
    }
}

/// What a no at this step means.
fn code_of(step: Step, reply: &Reply) -> &'static str {
    if let Some(row) = ROWS.iter().find(|row| row.fits(step, reply)) {
        return row.code;
    }
    if reply.is_for_now() {
        return codes::SERVER_BUSY;
    }
    match step {
        // It takes nothing from anybody now. That is no reason to give a mail up.
        Step::Greeting => codes::SERVER_BUSY,
        Step::Encryption => codes::SERVER_NOT_USABLE,
        Step::SignIn => codes::LOGIN_REFUSED,
        Step::Sender => codes::DOMAIN_NOT_VERIFIED,
        Step::Recipient | Step::Text | Step::End => codes::MESSAGE_REFUSED,
    }
}

/// The error of a talk that ended without a taken mail. `host` and `port` stand only in the sentence for the person who
/// typed them, never in the log.
pub(crate) fn error(host: &str, port: u16, trouble: &Trouble) -> CallError {
    let not_reached = |log: String| {
        let sentence = format!("{host} did not answer on port {port}.");
        failed(codes::NOT_REACHED, log).person(sentence)
    };
    match trouble {
        Trouble::NotOpened(why) if why.reason == Reason::NoPlace => {
            no_place("SMTP: no place for one more connection")
        }
        Trouble::NotOpened(why) => unusable(why.reason).map_or_else(
            || not_reached(format!("SMTP: connection, {:?}", why.reason)),
            |(log, sentence)| failed(codes::SERVER_NOT_USABLE, log).person(sentence),
        ),
        Trouble::NoEncryption => {
            failed(codes::SERVER_NOT_USABLE, "SMTP: no encryption").person(NO_ENCRYPTION)
        }
        Trouble::NoSignIn => {
            let sentence = format!("{host} offers no sign-in with a user name and a password.");
            failed(codes::LOGIN_REFUSED, "SMTP: no way to sign in").person(sentence)
        }
        Trouble::NotAMail => failed(
            codes::MESSAGE_REFUSED,
            "SMTP: a mail no server takes safely",
        ),
        Trouble::Refused(step, reply) => refused(host, *step, reply),
        Trouble::Broken(step) => not_reached(format!("SMTP: the line broke at {}", step.word())),
        Trouble::Lost => failed(codes::OUTCOME_UNKNOWN, "SMTP: the line broke at the end"),
    }
}

/// The reasons Microsoft gives for a mailbox that may not sign in over SMTP, beside a wrong password.
const SWITCHED_OFF: [&str; 3] = ["5.7.3", "5.7.57", "5.7.139"];

const NO_ENCRYPTION: &str = "This server offers no encryption. Mail is not sent without it.";
const INSIDE: &str = "This server is inside a private network. Pinler does not connect there.";
const NOT_TRUSTED: &str = "The certificate of this server cannot be trusted. It has to be for exactly this server name, from a known authority, and not expired.";
const NOT_ALLOWED: &str = "Pinler may not connect to this server at this port.";

/// What a server that cannot be used as it is has to change. None: it was not reached, and may be later.
const fn unusable(reason: Reason) -> Option<(&'static str, &'static str)> {
    match reason {
        Reason::AddressNotPublic => Some(("SMTP: an address inside a private network", INSIDE)),
        Reason::CertificateExpired
        | Reason::CertificateForAnotherName
        | Reason::CertificateNotVerified
        | Reason::CertificateSelfSigned => Some(("SMTP: a certificate not trusted", NOT_TRUSTED)),
        Reason::HostNotGranted
        | Reason::PortNotAllowed
        | Reason::SchemeNotAllowed
        | Reason::RequestNotValid => Some(("SMTP: a connection not allowed", NOT_ALLOWED)),
        _ => None,
    }
}

fn refused(host: &str, step: Step, reply: &Reply) -> CallError {
    let reason = reply.reason.as_deref().unwrap_or("no reason");
    let code = code_of(step, reply);
    let error = failed(
        code,
        format!("SMTP: {}, {} {reason}", step.word(), reply.code),
    );
    let sentence = match code {
        codes::SERVER_NOT_USABLE => {
            return failed(code, "SMTP: no encryption").person(NO_ENCRYPTION);
        }
        // Google answers 534 to the password of the account itself.
        codes::LOGIN_REFUSED if reply.code == 534 => format!(
            "{host} does not take this password. Many providers want an app password here: make one in your account there and save it."
        ),
        codes::LOGIN_REFUSED if SWITCHED_OFF.contains(&reason) => format!(
            "{host} refused the sign-in. Check user name and password, and that sending over SMTP is switched on for this mailbox."
        ),
        codes::LOGIN_REFUSED => {
            format!("{host} refused the sign-in. Check user name and password.")
        }
        codes::ACCOUNT_STOPPED => format!("{host} does not let this account send. Ask them why."),
        codes::DOMAIN_NOT_VERIFIED => format!(
            "{host} does not send for this address. Check that this user name may send as it."
        ),
        _ => return error,
    };
    error.person(sentence)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use ever_pinler_plugin_api::outbound::OutboundError;

    use super::*;

    const HOST: &str = "smtp.example.com";

    fn said(step: Step, code: u16, reason: &str) -> CallError {
        let reason = (!reason.is_empty()).then(|| reason.to_owned());
        error(HOST, 587, &Trouble::Refused(step, Reply { code, reason }))
    }

    #[test]
    fn a_no_means_what_its_step_and_its_numbers_say() {
        for (step, code, reason, expected) in [
            (Step::Greeting, 421, "", "server_busy"),
            (Step::Greeting, 554, "", "server_busy"),
            (Step::Encryption, 454, "4.7.0", "server_busy"),
            (Step::Encryption, 502, "", "server_not_usable"),
            (Step::SignIn, 454, "4.7.0", "server_busy"),
            (Step::SignIn, 534, "5.7.9", "login_refused"),
            (Step::SignIn, 535, "5.7.8", "login_refused"),
            (Step::Sender, 530, "5.7.0", "login_refused"),
            (Step::Sender, 550, "5.1.8", "domain_not_verified"),
            (Step::Sender, 550, "5.7.1", "domain_not_verified"),
            (Step::Sender, 550, "5.4.5", "too_many_requests"),
            (Step::Sender, 552, "5.3.4", "message_refused"),
            (Step::Recipient, 450, "4.2.1", "server_busy"),
            (Step::Recipient, 550, "5.1.1", "recipient_refused"),
            (Step::Recipient, 550, "5.1.8", "domain_not_verified"),
            (Step::Recipient, 550, "", "message_refused"),
            (Step::Recipient, 550, "5.7.1", "message_refused"),
            (Step::Recipient, 554, "", "message_refused"),
            (Step::End, 421, "4.7.28", "too_many_requests"),
            (Step::End, 451, "", "server_busy"),
            (Step::End, 550, "5.1.8", "account_stopped"),
            (Step::End, 550, "5.7.60", "domain_not_verified"),
            (Step::End, 554, "5.6.0", "message_refused"),
        ] {
            assert_eq!(
                said(step, code, reason).code,
                expected,
                "{step:?} {code} {reason}"
            );
        }
    }

    #[test]
    fn a_refused_sign_in_says_what_else_it_can_be() {
        for (code, reason, hint) in [
            (535, "5.7.8", "Check user name and password."),
            (534, "5.7.9", "an app password"),
            (535, "5.7.139", "sending over SMTP is switched on"),
            (535, "5.7.3", "sending over SMTP is switched on"),
        ] {
            let sentence = said(Step::SignIn, code, reason).person;
            let sentence = sentence.expect("a sentence");
            assert!(sentence.contains(hint), "{code} {reason}: {sentence}");
        }
    }

    #[test]
    fn what_stops_a_sender_says_what_to_do_and_no_log_names_the_server() {
        let troubles = [
            Trouble::NoEncryption,
            Trouble::NoSignIn,
            Trouble::Refused(
                Step::SignIn,
                Reply {
                    code: 535,
                    reason: None,
                },
            ),
            Trouble::Refused(
                Step::Encryption,
                Reply {
                    code: 502,
                    reason: None,
                },
            ),
            Trouble::Refused(
                Step::Sender,
                Reply {
                    code: 550,
                    reason: None,
                },
            ),
        ];
        let reasons = [
            Reason::AddressNotPublic,
            Reason::CertificateExpired,
            Reason::CertificateSelfSigned,
            Reason::PortNotAllowed,
        ];
        let closed = reasons.map(|reason| Trouble::NotOpened(OutboundError::new(reason, HOST)));
        for trouble in troubles.into_iter().chain(closed) {
            let error = error(HOST, 587, &trouble);
            assert_eq!(error.kind, Failure::Halt, "{trouble:?}");
            assert!(
                error.person.is_some_and(|text| text.ends_with('.')),
                "{trouble:?}"
            );
            assert!(!error.log.contains(HOST), "{trouble:?}");
        }
    }

    #[test]
    fn only_a_line_that_broke_at_the_end_is_not_known() {
        let kind = |trouble: &Trouble| {
            let error = error(HOST, 465, trouble);
            (error.code.into_owned(), error.kind)
        };
        let again = ("not_reached".to_owned(), Failure::Retry);
        for reason in [
            Reason::NameNotFound,
            Reason::ConnectionRefused,
            Reason::ConnectionTimedOut,
            Reason::ConnectionClosed,
            Reason::Other,
        ] {
            let closed = Trouble::NotOpened(OutboundError::new(reason, HOST));
            assert_eq!(kind(&closed), again, "{reason:?}");
        }
        for step in [Step::Greeting, Step::SignIn, Step::Recipient, Step::Text] {
            assert_eq!(kind(&Trouble::Broken(step)), again, "{step:?}");
        }
        let full = Trouble::NotOpened(OutboundError::new(Reason::NoPlace, HOST));
        assert_eq!(kind(&full), ("no_place".to_owned(), Failure::Retry));
        assert_eq!(error(HOST, 465, &full).person, None, "it is not the server");
        let unknown = ("outcome_unknown".to_owned(), Failure::Permanent);
        assert_eq!(kind(&Trouble::Lost), unknown);
        let sentence = error(HOST, 465, &Trouble::Broken(Step::Greeting)).person;
        assert_eq!(
            sentence.as_deref(),
            Some("smtp.example.com did not answer on port 465.")
        );
    }
}
