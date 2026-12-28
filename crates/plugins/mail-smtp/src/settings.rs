// SPDX-License-Identifier: Apache-2.0
//! The senders of the installation, read from the variables the old product read, by its rules.
//!
//! A sender is an SMTP address and a `From`. The address is read as the old mail library read it:
//! `smtp:` talks in the clear and upgrades with STARTTLS when the server offers it, `smtps:` starts with TLS, and
//! `direct:` is a plain `smtp:` that may still say `?secure=true`. Without a port, 465 when the connection starts with
//! TLS and 587 otherwise; port 465 without `secure` starts with TLS too. The query adds `requireTLS`, `ignoreTLS`,
//! `name`, `authMethod`, `tls.rejectUnauthorized`, `tls.servername` and the three time limits, and the library ignored
//! every other key, so this does as well.

use std::str::FromStr;

use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::secret::Secret;
use ever_pinler_mail_api::SenderName;
use lettre::message::Mailbox;
use time::Duration;
use url::Url;

/// The address of the installation's mail server.
pub(crate) const AUTH_URL: &str = "PINLER_AUTH_SMTP_URL";
/// The `From` of the installation's mail.
pub(crate) const AUTH_FROM: &str = "PINLER_AUTH_EMAIL_FROM";
/// The address of the mail server for alerts.
pub(crate) const ALERT_URL: &str = "PINLER_ALERT_EMAIL_SMTP_URL";
/// The `From` of alerts.
pub(crate) const ALERT_FROM: &str = "PINLER_ALERT_EMAIL_FROM";

/// What a person reads when the installation's sender is not set up (`apps/api/src/browser-auth.ts:102`).
pub(crate) const INSTALLATION_UNAVAILABLE: &str = "Sign-in mail is unavailable.";
/// What a person reads when no sender for alerts is set up (`packages/plugins/alert-email/index.mjs:22`).
pub(crate) const ALERTS_UNAVAILABLE: &str = "Set PINLER_ALERT_EMAIL_SMTP_URL and PINLER_ALERT_EMAIL_FROM, or the sign-in mail settings, to email research alerts.";

/// How the conversation is kept private.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Security {
    /// TLS from the first byte.
    Implicit,
    /// In the clear, then STARTTLS when the server offers it. `required` refuses a server that does not.
    StartTls { required: bool },
    /// In the clear all along.
    Clear,
}

/// The login of a sender.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Login {
    pub(crate) user: String,
    pub(crate) password: Secret,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Login(hidden)")
    }
}

/// Which login method goes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoginMethod {
    Plain,
    Login,
}

/// How long each part of a conversation may take, as the old library allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    /// The connection itself: two minutes.
    pub(crate) connection: Duration,
    /// The greeting of the server once connected: thirty seconds.
    pub(crate) greeting: Duration,
    /// Any later answer: ten minutes.
    pub(crate) socket: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connection: Duration::minutes(2),
            greeting: Duration::seconds(30),
            socket: Duration::minutes(10),
        }
    }
}

/// A mail server and how to talk to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Server {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) security: Security,
    /// The name the certificate must carry.
    pub(crate) tls_name: String,
    /// Whether a certificate nobody vouches for is taken: only `tls.rejectUnauthorized=false` says so.
    pub(crate) accept_invalid_certificates: bool,
    pub(crate) login: Option<Login>,
    pub(crate) login_method: Option<LoginMethod>,
    /// The name this side gives in `EHLO`; the name of the machine without one.
    pub(crate) hello: Option<String>,
    pub(crate) limits: Limits,
}

/// A sender that can send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sender {
    pub(crate) from: Mailbox,
    pub(crate) server: Server,
    /// The variable that holds the address of its server.
    pub(crate) variable: &'static str,
}

/// Why a sender cannot send: the sentence a person reads, and the reason for the log. Neither holds a value of a
/// variable, which can be a password or an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unusable {
    pub(crate) sentence: &'static str,
    pub(crate) reason: String,
    /// Whether its two variables are set, so one of them holds something of no use.
    pub(crate) is_wrong: bool,
}

/// The two senders the old product had.
#[derive(Debug, Clone)]
pub(crate) struct Senders {
    pub(crate) installation: Result<Sender, Unusable>,
    pub(crate) alerts: Result<Sender, Unusable>,
}

impl Senders {
    /// Reads both senders. The one for alerts has its own variables; when neither is set, it is the installation's.
    pub(crate) fn read(env: &DeclaredEnv) -> Self {
        let value = |name: &str| {
            let secret = env.secret(name).map(Secret::reveal);
            let text = secret.or_else(|| env.get(name)).map(str::trim);
            text.filter(|text| !text.is_empty())
        };
        let installation = sender(value(AUTH_URL), value(AUTH_FROM), [AUTH_URL, AUTH_FROM]);
        let are_set = |url, from| value(url).is_some() && value(from).is_some();
        let installation = installation.map_err(|reason| Unusable {
            sentence: INSTALLATION_UNAVAILABLE,
            reason,
            is_wrong: are_set(AUTH_URL, AUTH_FROM),
        });
        let has_own = value(ALERT_URL).is_some() || value(ALERT_FROM).is_some();
        let [url, from] = if has_own {
            [ALERT_URL, ALERT_FROM]
        } else {
            [AUTH_URL, AUTH_FROM]
        };
        let alerts = sender(value(url), value(from), [url, from]);
        let alerts = alerts.map_err(|reason| Unusable {
            sentence: ALERTS_UNAVAILABLE,
            reason,
            is_wrong: are_set(url, from),
        });
        Self {
            installation,
            alerts,
        }
    }

    /// The sender of this name, or None for a name nobody set up.
    pub(crate) fn get(&self, name: &SenderName) -> Option<&Result<Sender, Unusable>> {
        if *name == SenderName::INSTALLATION {
            return Some(&self.installation);
        }
        if *name == SenderName::ALERTS {
            return Some(&self.alerts);
        }
        None
    }

    /// The variables whose address turns the check of the certificate off, each once.
    pub(crate) fn unchecked(&self) -> Vec<&'static str> {
        let senders = [&self.installation, &self.alerts].into_iter().flatten();
        let unchecked = senders.filter(|sender| sender.server.accept_invalid_certificates);
        let mut variables: Vec<&str> = unchecked.map(|sender| sender.variable).collect();
        variables.dedup();
        variables
    }

    /// Each sender with its name.
    pub(crate) fn all(&self) -> [(SenderName, &Result<Sender, Unusable>); 2] {
        [
            (SenderName::INSTALLATION, &self.installation),
            (SenderName::ALERTS, &self.alerts),
        ]
    }
}

fn sender(
    url: Option<&str>,
    from: Option<&str>,
    [url_name, from_name]: [&'static str; 2],
) -> Result<Sender, String> {
    let url = url.ok_or_else(|| format!("{url_name} is not set"))?;
    let server = server(url).map_err(|why| format!("{url_name} {why}"))?;
    let from = from.ok_or_else(|| format!("{from_name} is not set"))?;
    let from = Mailbox::from_str(from).map_err(|_| format!("{from_name} is not a mail address"))?;
    Ok(Sender {
        from,
        server,
        variable: url_name,
    })
}

/// What the address of a server says, as the old library read it. The answer never repeats the address.
pub(crate) fn server(text: &str) -> Result<Server, &'static str> {
    let url = Url::parse(text).map_err(|_| "is not an address")?;
    let scheme_secure = match url.scheme() {
        "smtp" => Some(false),
        "smtps" => Some(true),
        "direct" => None,
        _ => return Err("does not start with smtp:, smtps: or direct:"),
    };
    let query = Query::of(&url);
    let secure = scheme_secure.or_else(|| query.get("secure").map(truthy));
    let port = url.port().filter(|port| *port != 0);
    let implicit = secure.unwrap_or(false) || (secure.is_none() && port == Some(465));
    let port = port.unwrap_or(if implicit { 465 } else { 587 });
    let host = url
        .host_str()
        .filter(|host| !host.is_empty())
        .unwrap_or("localhost");
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let require = query.get("requireTLS").is_some_and(truthy);
    let ignore = query.get("ignoreTLS").is_some_and(truthy);
    let security = match (implicit, require, ignore) {
        (true, _, _) => Security::Implicit,
        (false, true, _) => Security::StartTls { required: true },
        (false, false, true) => Security::Clear,
        (false, false, false) => Security::StartTls { required: false },
    };
    let tls_name = query.get("tls.servername").filter(|name| !name.is_empty());
    let tls_name = tls_name.map_or_else(|| host.clone(), str::to_owned);
    let defaults = Limits::default();
    Ok(Server {
        port,
        security,
        tls_name,
        accept_invalid_certificates: query.get("tls.rejectUnauthorized") == Some("false"),
        login: login(&url),
        login_method: query.get("authMethod").and_then(login_method),
        hello: query
            .get("name")
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        limits: Limits {
            connection: query
                .milliseconds("connectionTimeout")
                .unwrap_or(defaults.connection),
            greeting: query
                .milliseconds("greetingTimeout")
                .unwrap_or(defaults.greeting),
            socket: query
                .milliseconds("socketTimeout")
                .unwrap_or(defaults.socket),
        },
        host,
    })
}

fn login(url: &Url) -> Option<Login> {
    let user = decode(url.username());
    let password = url.password().map_or_else(String::new, decode);
    if user.is_empty() && password.is_empty() {
        return None;
    }
    Some(Login {
        user,
        password: Secret::new(password),
    })
}

fn login_method(name: &str) -> Option<LoginMethod> {
    match name.trim().to_ascii_uppercase().as_str() {
        "PLAIN" => Some(LoginMethod::Plain),
        "LOGIN" => Some(LoginMethod::Login),
        _ => None,
    }
}

/// The keys of a query, the first value of each, as the old library kept them.
struct Query(Vec<(String, String)>);

impl Query {
    fn of(url: &Url) -> Self {
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (key, value) in url.query_pairs() {
            if !pairs.iter().any(|(known, _)| *known == key) {
                pairs.push((key.into_owned(), value.into_owned()));
            }
        }
        Self(pairs)
    }

    fn get(&self, key: &str) -> Option<&str> {
        let mut pairs = self.0.iter();
        pairs
            .find(|(known, _)| known == key)
            .map(|(_, value)| value.as_str())
    }

    /// A time limit in milliseconds. Zero or a word means the default, as it did.
    fn milliseconds(&self, key: &str) -> Option<Duration> {
        let value = self.get(key)?.trim().parse::<f64>().ok()?;
        let is_usable = value.is_finite() && value > 0.0;
        is_usable.then(|| Duration::seconds_f64(value / 1000.0))
    }
}

/// Whether a value of the query reads as true: `false`, zero and nothing read as false, any other value as true.
fn truthy(value: &str) -> bool {
    let value = value.trim();
    if value == "false" {
        return false;
    }
    value
        .parse::<f64>()
        .map_or(!value.is_empty(), |number| number != 0.0)
}

/// Percent-decodes a part of the address. A part that does not decode stays as it was, as it did.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = bytes
            .get(index + 1..index + 3)
            .filter(|_| bytes[index] == b'%');
        let value = escaped
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(value) = value {
            decoded.push(value);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::{Env, EnvVar};

    use super::*;

    fn read(text: &str) -> Server {
        server(text).expect("a server")
    }

    #[test]
    fn the_scheme_and_the_port_decide_how_it_starts() {
        let cases = [
            (
                "smtp://mail.example.com",
                587,
                Security::StartTls { required: false },
            ),
            ("smtps://mail.example.com", 465, Security::Implicit),
            (
                "smtp://mail.example.com:465",
                465,
                Security::StartTls { required: false },
            ),
            (
                "direct://mail.example.com",
                587,
                Security::StartTls { required: false },
            ),
            ("direct://mail.example.com:465", 465, Security::Implicit),
            (
                "direct://mail.example.com?secure=true",
                465,
                Security::Implicit,
            ),
            (
                "direct://mail.example.com:465?secure=false",
                465,
                Security::StartTls { required: false },
            ),
            (
                "SMTP://mail.example.com:2525",
                2525,
                Security::StartTls { required: false },
            ),
            ("smtps://mail.example.com:0", 465, Security::Implicit),
        ];
        for (text, port, security) in cases {
            let server = read(text);
            assert_eq!((server.port, server.security), (port, security), "{text}");
        }
    }

    #[test]
    fn the_scheme_wins_over_the_query() {
        assert_eq!(
            read("smtp://mail.example.com?secure=true").security,
            Security::StartTls { required: false }
        );
        assert_eq!(
            read("smtps://mail.example.com?secure=false").security,
            Security::Implicit
        );
    }

    #[test]
    fn the_query_requires_or_ignores_starttls() {
        assert_eq!(
            read("smtp://mail.example.com?requireTLS=true").security,
            Security::StartTls { required: true }
        );
        assert_eq!(
            read("smtp://mail.example.com?ignoreTLS=true").security,
            Security::Clear
        );
        assert_eq!(
            read("smtp://mail.example.com?ignoreTLS=1&requireTLS=yes").security,
            Security::StartTls { required: true }
        );
        assert_eq!(
            read("smtp://mail.example.com?ignoreTLS=false").security,
            Security::StartTls { required: false }
        );
        assert_eq!(
            read("smtp://mail.example.com?ignoreTLS=0").security,
            Security::StartTls { required: false }
        );
        assert_eq!(
            read("smtps://mail.example.com?ignoreTLS=true").security,
            Security::Implicit
        );
    }

    #[test]
    fn the_login_is_decoded_and_never_printed() {
        let server = read("smtp://ops%40example.com:p%40ss%3Aword@mail.example.com");
        let login = server.login.expect("a login");
        assert_eq!(
            (login.user.as_str(), login.password.reveal()),
            ("ops@example.com", "p@ss:word")
        );
        assert_eq!(format!("{login:?}"), "Login(hidden)");
        assert_eq!(read("smtp://mail.example.com").login, None);
        let only_password = read("smtp://:made-up@mail.example.com")
            .login
            .expect("a login");
        assert_eq!(only_password.user, "");
        assert_eq!(decode("100%zz%4"), "100%zz%4");
    }

    #[test]
    fn the_rest_of_the_query_is_read_as_it_was() {
        let server = read(
            "smtp://mail.example.com?name=relay.example.com&authMethod=login&tls.rejectUnauthorized=false\
             &tls.servername=cert.example.com&connectionTimeout=5000&greetingTimeout=0&socketTimeout=soon&pool=true",
        );
        assert_eq!(server.hello.as_deref(), Some("relay.example.com"));
        assert_eq!(server.login_method, Some(LoginMethod::Login));
        assert!(server.accept_invalid_certificates);
        assert_eq!(server.tls_name, "cert.example.com");
        assert_eq!(server.limits.connection, Duration::seconds(5));
        assert_eq!(server.limits.greeting, Limits::default().greeting);
        assert_eq!(server.limits.socket, Limits::default().socket);
        let strict = read("smtp://mail.example.com?tls.rejectUnauthorized=0&name=");
        assert!(!strict.accept_invalid_certificates);
        assert_eq!(
            (strict.hello, strict.tls_name.as_str()),
            (None, "mail.example.com")
        );
    }

    #[test]
    fn a_server_without_a_host_is_this_machine() {
        assert_eq!(read("smtp:").host, "localhost");
        assert_eq!(read("smtp://[::1]:2525").host, "::1");
    }

    #[test]
    fn an_address_of_another_kind_is_refused_without_repeating_it() {
        for text in [
            "https://mail.example.com",
            "mail.example.com",
            "file:///etc/passwd",
        ] {
            let refused = server(text).expect_err(text);
            assert!(
                !refused.contains("example") && !refused.contains("passwd"),
                "{refused}"
            );
        }
    }

    fn senders(values: &[(&str, &str)]) -> Senders {
        let pairs = values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        let env = Env::from_source(pairs.collect::<HashMap<String, String>>());
        let declared = [
            EnvVar::optional(AUTH_URL, "").secret(),
            EnvVar::optional(AUTH_FROM, ""),
            EnvVar::optional(ALERT_URL, "").secret(),
            EnvVar::optional(ALERT_FROM, ""),
        ];
        Senders::read(&env.declared(&declared).expect("declared"))
    }

    const URL: &str = "smtp://made-up:made-up@mail.example.com";

    #[test]
    fn alerts_use_the_installations_sender_without_their_own() {
        let both = senders(&[(AUTH_URL, URL), (AUTH_FROM, "Pinler <mail@example.com>")]);
        let installation = both.installation.expect("set up");
        assert_eq!(both.alerts.expect("the same"), installation);
        assert_eq!(installation.from.email.to_string(), "mail@example.com");
    }

    #[test]
    fn alerts_with_one_variable_of_their_own_never_fall_back() {
        let own = senders(&[
            (AUTH_URL, URL),
            (AUTH_FROM, "mail@example.com"),
            (ALERT_FROM, "alerts@example.com"),
        ]);
        let refused = own.alerts.expect_err("half set up");
        assert_eq!(refused.sentence, ALERTS_UNAVAILABLE);
        assert_eq!(refused.reason, "PINLER_ALERT_EMAIL_SMTP_URL is not set");
        assert!(own.installation.is_ok());
    }

    #[test]
    fn a_sender_set_up_wrong_says_why_without_its_values() {
        let wrong = senders(&[
            (AUTH_URL, "https://made-up:secret-word@mail.example.com"),
            (AUTH_FROM, "  "),
        ]);
        let refused = wrong.installation.expect_err("wrong");
        assert_eq!(refused.sentence, INSTALLATION_UNAVAILABLE);
        assert_eq!(
            refused.reason,
            "PINLER_AUTH_SMTP_URL does not start with smtp:, smtps: or direct:"
        );
        let alerts = wrong.alerts.expect_err("the same");
        assert_eq!(alerts.sentence, ALERTS_UNAVAILABLE);
        let bad_from = senders(&[(AUTH_URL, URL), (AUTH_FROM, "Marie Example")]);
        let refused = bad_from.installation.expect_err("no address");
        assert_eq!(
            refused.reason,
            "PINLER_AUTH_EMAIL_FROM is not a mail address"
        );
        let nothing = senders(&[]);
        assert_eq!(
            nothing.installation.expect_err("unset").reason,
            "PINLER_AUTH_SMTP_URL is not set"
        );
    }

    #[test]
    fn an_address_that_turns_the_check_off_is_named_once() {
        let open = "smtp://mail.example.com?tls.rejectUnauthorized=false";
        let from = "mail@example.com";
        let own = [(AUTH_URL, URL), (AUTH_FROM, from), (ALERT_FROM, from)];
        let unchecked = |auth, alert| {
            let [_, auth_from, alert_from] = own;
            let set = [(AUTH_URL, auth), auth_from, (ALERT_URL, alert), alert_from];
            senders(&set).unchecked()
        };
        assert_eq!(unchecked(URL, URL), Vec::<&str>::new());
        assert_eq!(unchecked(open, URL), [AUTH_URL]);
        assert_eq!(unchecked(URL, open), [ALERT_URL]);
        assert_eq!(unchecked(open, open), [AUTH_URL, ALERT_URL]);
        let shared = senders(&[(AUTH_URL, open), (AUTH_FROM, from)]);
        assert_eq!(shared.unchecked(), [AUTH_URL], "both senders use it");
    }

    #[test]
    fn values_are_trimmed_as_they_were() {
        let spaced = senders(&[
            (ALERT_URL, "  smtps://mail.example.com  "),
            (ALERT_FROM, " alerts@example.com "),
        ]);
        assert!(
            spaced
                .get(&SenderName::parse("newsletter").expect("a name"))
                .is_none()
        );
        let alerts = spaced.alerts.expect("set up");
        assert_eq!(alerts.server.security, Security::Implicit);
    }
}
