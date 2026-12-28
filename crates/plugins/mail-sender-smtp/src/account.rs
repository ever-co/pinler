// SPDX-License-Identifier: Apache-2.0
//! The server and the sign-in of an account, as a person typed them.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::secret::Secret;
use ever_pinler_mail_sender_api::ServerHost;
use ever_pinler_mail_sender_api::failure::{codes, failed};
use ever_pinler_mail_service::filled;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_smtp_talk::Encryption;

use crate::fields;

/// The ports a mail is handed over at. Port 25 is for servers among each other.
pub const PORTS: [u16; 3] = [ENCRYPTED, ASKED, 2525];
/// The usual port of a server that encrypts from the start.
const ENCRYPTED: u16 = 465;
/// The usual port of a server that is asked to encrypt.
const ASKED: u16 = 587;

const WRONG_PORT: &str =
    "Mail is handed over at port 465, 587 or 2525. Leave the port empty for the usual one.";
const WRONG_ENCRYPTION: &str =
    "Write start for encryption from the start, later for STARTTLS, or leave the field empty.";
const NO_SIGN_IN: &str = "Fill in the user name and the password of your mail server.";

/// An account that can be used.
#[derive(Debug)]
pub(crate) struct Account {
    pub(crate) host: ServerHost,
    pub(crate) port: u16,
    pub(crate) encryption: Encryption,
    pub(crate) user: String,
    pub(crate) password: Secret,
}

/// Reads the fields. The errors never repeat what was typed.
pub(crate) fn read(handle: &HostHandle) -> Answer<Account> {
    let typed = filled(handle, fields::HOST).unwrap_or_default();
    let host = ServerHost::parse(typed);
    let host = host.map_err(|why| not_usable("the server is no name", why.sentence()))?;
    let encryption = encryption(filled(handle, fields::ENCRYPTION))?;
    let port = port(filled(handle, fields::PORT), encryption)?;
    let user = filled(handle, fields::USER);
    let password = filled(handle, fields::PASSWORD);
    let (Some(user), Some(password)) = (user, password) else {
        return Err(failed(codes::LOGIN_REFUSED, "SMTP: no sign-in").person(NO_SIGN_IN));
    };
    Ok(Account {
        host,
        port,
        // Port 465 is for encryption from the start (RFC 8314), and the others for the one that is asked for.
        encryption: encryption.unwrap_or(if port == ENCRYPTED {
            Encryption::FromTheStart
        } else {
            Encryption::WhenAsked
        }),
        user: user.to_owned(),
        password: Secret::new(password),
    })
}

fn not_usable(log: &'static str, sentence: &str) -> CallError {
    failed(codes::SERVER_NOT_USABLE, log).person(sentence)
}

fn encryption(typed: Option<&str>) -> Answer<Option<Encryption>> {
    let Some(typed) = typed else {
        return Ok(None);
    };
    match typed.to_ascii_lowercase().as_str() {
        "start" => Ok(Some(Encryption::FromTheStart)),
        "later" => Ok(Some(Encryption::WhenAsked)),
        _ => Err(not_usable(
            "the encryption is no word we know",
            WRONG_ENCRYPTION,
        )),
    }
}

fn port(typed: Option<&str>, encryption: Option<Encryption>) -> Answer<u16> {
    let Some(typed) = typed else {
        let is_asked = encryption == Some(Encryption::WhenAsked);
        return Ok(if is_asked { ASKED } else { ENCRYPTED });
    };
    let port = typed.parse().ok().filter(|port| PORTS.contains(port));
    port.ok_or_else(|| not_usable("the port is none for handing mail over", WRONG_PORT))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ever_pinler_core::contract::Failure;
    use ever_pinler_test_utils::test_clock;

    use super::*;
    use crate::PLUGIN_ID;

    fn read_with(changed: &[(&'static str, &'static str)]) -> Answer<Account> {
        let mut typed = [
            (fields::HOST, "smtp.example.com"),
            (fields::PORT, ""),
            (fields::ENCRYPTION, ""),
            (fields::USER, "ada"),
            (fields::PASSWORD, "made-up"),
        ];
        for (name, value) in &mut typed {
            let changed = changed.iter().find(|(other, _)| other == name);
            *value = changed.map_or(*value, |(_, changed)| changed);
        }
        let builder = HostHandle::builder(PLUGIN_ID, Arc::new(test_clock()));
        read(&builder.credentials(typed).build())
    }

    #[test]
    fn the_port_and_the_encryption_follow_from_each_other() {
        for (port, encryption, expected) in [
            ("", "", (465, Encryption::FromTheStart)),
            ("465", "", (465, Encryption::FromTheStart)),
            ("587", "", (587, Encryption::WhenAsked)),
            (" 2525 ", "", (2525, Encryption::WhenAsked)),
            ("", "later", (587, Encryption::WhenAsked)),
            ("", "Start", (465, Encryption::FromTheStart)),
            ("2525", "start", (2525, Encryption::FromTheStart)),
        ] {
            let typed = [(fields::PORT, port), (fields::ENCRYPTION, encryption)];
            let account = read_with(&typed).expect("an account");
            assert_eq!(
                (account.port, account.encryption),
                expected,
                "{port} {encryption}"
            );
        }
    }

    #[test]
    fn what_cannot_be_used_is_told_without_repeating_it() {
        for (name, value) in [
            (fields::HOST, ""),
            (fields::HOST, "smtp://ada:made-up@smtp.example.com"),
            (
                fields::HOST,
                "smtp.example.com?tls.rejectUnauthorized=false",
            ),
            (fields::PORT, "25"),
            (fields::PORT, "made-up"),
            (fields::ENCRYPTION, "none"),
            (fields::ENCRYPTION, "made-up"),
        ] {
            let error = read_with(&[(name, value)]).expect_err("not usable");
            assert_eq!(
                (&*error.code, error.kind),
                ("server_not_usable", Failure::Halt)
            );
            let said = format!("{} {}", error.log, error.person.expect("a sentence"));
            assert!(!said.contains("made-up"), "{said}");
        }
        for name in [fields::USER, fields::PASSWORD] {
            let error = read_with(&[(name, " ")]).expect_err("no sign-in");
            assert_eq!(error.code, "login_refused");
        }
        let account = read_with(&[]).expect("an account");
        assert!(!format!("{account:?}").contains("made-up"));
    }
}
