// SPDX-License-Identifier: Apache-2.0
//! The mail server a person names for their own mail.

use url::Host;

/// The host of a mail server as a person typed it: a name such as `smtp.example.com`, or an address of the network, and
/// nothing else. Its port, its encryption and its login have fields of their own.
///
/// The operator of a server writes a whole address into a setting (`PINLER_AUTH_SMTP_URL`), and what follows its question
/// mark can turn the check of the certificate off. That stays with the operator. A plugin that takes a mail server from
/// a person reads it with [`ServerHost::parse`], so no person can turn the check off, and always makes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ServerHost(String);

/// Why a text names no mail server. It is shown to the person as it is, and never repeats what they typed, which can
/// hold a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoServerHost {
    /// It carries options behind a question mark, as the setting of an operator may.
    Options,
    /// It is no plain host.
    NotAHost,
}

impl NoServerHost {
    /// The sentence for the person.
    #[must_use]
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::Options => {
                "Leave out the question mark and everything after it. Pinler always checks the certificate of your mail server."
            }
            Self::NotAHost => {
                "Type only the name of your mail server, such as smtp.example.com. Its port, user name and password have their own fields."
            }
        }
    }
}

impl std::fmt::Display for NoServerHost {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.sentence())
    }
}

impl std::error::Error for NoServerHost {}

impl ServerHost {
    /// Reads what a person typed.
    pub fn parse(typed: &str) -> Result<Self, NoServerHost> {
        if typed.contains('?') {
            return Err(NoServerHost::Options);
        }
        let host = Host::parse(typed.trim()).map_err(|_| NoServerHost::NotAHost)?;
        let is_a_host = match &host {
            Host::Domain(name) => name.chars().all(is_of_a_name),
            Host::Ipv4(_) | Host::Ipv6(_) => true,
        };
        if !is_a_host {
            return Err(NoServerHost::NotAHost);
        }
        Ok(Self(host.to_string()))
    }

    /// The host in small letters, one with letters of another script in its form for DNS, `xn--…`, and an IPv6 address in
    /// its brackets.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

const fn is_of_a_name(character: char) -> bool {
    matches!(character, 'a'..='z' | '0'..='9' | '-' | '.' | '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(typed: &str) -> Result<String, NoServerHost> {
        ServerHost::parse(typed).map(|host| host.as_str().to_owned())
    }

    #[test]
    fn a_name_or_an_address_of_the_network_is_a_mail_server() {
        for (typed, host) in [
            ("smtp.example.com", "smtp.example.com"),
            (" SMTP.Example.com ", "smtp.example.com"),
            ("bücher.example", "xn--bcher-kva.example"),
            ("mail", "mail"),
            ("192.0.2.7", "192.0.2.7"),
            ("[2001:db8::7]", "[2001:db8::7]"),
        ] {
            assert_eq!(read(typed).as_deref(), Ok(host), "{typed}");
        }
    }

    /// Each of these changes how the server of an operator is reached, or whether it is checked.
    #[test]
    fn nobody_turns_a_check_off_with_the_name_of_their_mail_server() {
        for option in [
            "tls.rejectUnauthorized=false",
            "tls.servername=other.example.com",
            "ignoreTLS=true",
            "secure=false",
        ] {
            for typed in [
                format!("smtp.example.com?{option}"),
                format!("smtps://ana:secret-word@smtp.example.com:465?{option}"),
            ] {
                assert_eq!(read(&typed), Err(NoServerHost::Options), "{typed}");
            }
            let hidden = option.replace('=', "%3D");
            for typed in [
                format!("smtp.example.com%3F{hidden}"),
                format!("smtp.example.com#{option}"),
                format!("smtp.example.com&{option}"),
            ] {
                assert_eq!(read(&typed), Err(NoServerHost::NotAHost), "{typed}");
            }
        }
    }

    #[test]
    fn what_has_a_field_of_its_own_is_no_part_of_the_name() {
        for typed in [
            "",
            "smtp://smtp.example.com",
            "smtp.example.com:465",
            "ana:secret-word@smtp.example.com",
            "smtp.example.com/mail",
            "smtp example com",
        ] {
            let refused = read(typed).expect_err(typed);
            assert_eq!(refused, NoServerHost::NotAHost, "{typed}");
            assert!(!refused.to_string().contains("secret-word"));
        }
    }
}
