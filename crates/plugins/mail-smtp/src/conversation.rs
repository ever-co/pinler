// SPDX-License-Identifier: Apache-2.0
//! One conversation with a mail server, step by step, each step within its time limit and within the time the caller
//! still waits.
//!
//! Until the message itself is written, a failure means nothing was sent, so the caller may try again. Once it is
//! written, the server may hold it: a lost answer is `answer_lost`, and the message is not sent twice.

use std::future::Future;

use ever_pinler_core::contract::{CallError, Failure};
use ever_pinler_mail_api::failure::codes;
use ever_pinler_mail_api::{MailFailure, Stage};
use lettre::transport::smtp::Error as SmtpError;
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{AsyncSmtpConnection, Certificate, TlsParameters};
use lettre::transport::smtp::commands::{Data, Mail, Rcpt};
use lettre::transport::smtp::extension::{ClientId, Extension, MailBodyParameter, MailParameter};
use lettre::transport::smtp::response::Severity;
use tokio::time::Instant;

use crate::settings::{LoginMethod, Security, Server};

/// How long closing may take once the answer is known, as the old library allowed.
const CLOSING: std::time::Duration = std::time::Duration::from_secs(5);

/// Who took the message, by their place in the list of recipients.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Delivered {
    pub(crate) accepted: Vec<usize>,
    pub(crate) rejected: Vec<usize>,
}

/// A mail server, and the certificates of the operator that may vouch for it beside the public ones, each as DER.
#[derive(Clone, Copy)]
pub(crate) struct Line<'a> {
    pub(crate) server: &'a Server,
    pub(crate) trusted: &'a [Vec<u8>],
}

/// One message from `from` to every recipient in `to`, written as `message`, before `deadline`.
pub(crate) async fn deliver(
    line: Line<'_>,
    from: &lettre::Address,
    to: &[lettre::Address],
    message: &[u8],
    deadline: Instant,
) -> Result<Delivered, CallError> {
    let clock = Clock { deadline };
    let mut connection = open(line, &clock).await?;
    let delivered = converse(&mut connection, line.server, from, to, message, &clock).await;
    let closing = clock.limit(CLOSING);
    if delivered.is_ok() {
        let _quit = tokio::time::timeout(closing, connection.quit()).await;
    } else {
        let _closed = tokio::time::timeout(closing, connection.abort()).await;
    }
    delivered
}

/// The time the caller still waits.
struct Clock {
    deadline: Instant,
}

impl Clock {
    fn limit(&self, limit: std::time::Duration) -> std::time::Duration {
        let left = self.deadline.saturating_duration_since(Instant::now());
        limit.min(left)
    }

    /// The step within its own limit and the caller's. A step that runs out of time is a failure at `stage`.
    async fn step<T>(
        &self,
        limit: std::time::Duration,
        stage: Stage,
        step: impl Future<Output = Result<T, SmtpError>>,
    ) -> Result<T, CallError> {
        match tokio::time::timeout(self.limit(limit), step).await {
            Ok(answer) => answer.map_err(|error| failed(stage, &error)),
            Err(_) => {
                Err(MailFailure::at(Stage::Timeout, None).error(Failure::Retry, codes::NOT_REACHED))
            }
        }
    }
}

fn std_duration(duration: time::Duration) -> std::time::Duration {
    std::time::Duration::try_from(duration).unwrap_or_default()
}

/// Connected, private when the sender asks for it, and logged in.
async fn open(line: Line<'_>, clock: &Clock) -> Result<AsyncSmtpConnection, CallError> {
    let server = line.server;
    let hello = server
        .hello
        .clone()
        .map_or_else(ClientId::default, ClientId::Domain);
    let socket = std_duration(server.limits.socket);
    let implicit = match server.security {
        Security::Implicit => Some(tls(line)?),
        Security::StartTls { .. } | Security::Clear => None,
    };
    let connection_limit = std_duration(server.limits.connection);
    let address = (server.host.as_str(), server.port);
    let connect = AsyncSmtpConnection::connect_tokio1(
        address,
        Some(connection_limit),
        &hello,
        implicit,
        None,
    );
    let first_answer = connection_limit + std_duration(server.limits.greeting);
    let mut connection = clock.step(first_answer, Stage::Connection, connect).await?;
    if let Security::StartTls { required } = server.security {
        if connection.can_starttls() {
            let upgrade = connection.starttls(tls(line)?, &hello);
            clock.step(socket, Stage::Tls, upgrade).await?;
        } else if required {
            return Err(MailFailure::at(Stage::Tls, None).error(Failure::Halt, codes::TLS_FAILED));
        }
    }
    let Some(login) = &server.login else {
        return Ok(connection);
    };
    let mechanisms = match server.login_method {
        Some(LoginMethod::Login) => [Mechanism::Login, Mechanism::Plain],
        Some(LoginMethod::Plain) | None => [Mechanism::Plain, Mechanism::Login],
    };
    let info = connection.server_info();
    let offered = mechanisms
        .iter()
        .any(|mechanism| info.supports_auth_mechanism(*mechanism));
    if offered {
        let credentials = Credentials::new(login.user.clone(), login.password.reveal().to_owned());
        clock
            .step(
                socket,
                Stage::Auth,
                connection.auth(&mechanisms, &credentials),
            )
            .await?;
    }
    Ok(connection)
}

fn tls(line: Line<'_>) -> Result<TlsParameters, CallError> {
    let unusable = |_| MailFailure::at(Stage::Tls, None).error(Failure::Halt, codes::TLS_FAILED);
    let mut parameters = TlsParameters::builder(line.server.tls_name.clone())
        .dangerous_accept_invalid_certs(line.server.accept_invalid_certificates);
    for certificate in line.trusted {
        let certificate = Certificate::from_der(certificate.clone()).map_err(unusable)?;
        parameters = parameters.add_root_certificate(certificate);
    }
    parameters.build_rustls().map_err(unusable)
}

async fn converse(
    connection: &mut AsyncSmtpConnection,
    server: &Server,
    from: &lettre::Address,
    to: &[lettre::Address],
    message: &[u8],
    clock: &Clock,
) -> Result<Delivered, CallError> {
    let socket = std_duration(server.limits.socket);
    let parameters = mail_parameters(connection, from, to, message);
    let sender = Mail::new(Some(from.clone()), parameters);
    clock
        .step(socket, Stage::Envelope, connection.command(sender))
        .await?;
    let mut delivered = Delivered::default();
    let mut last_refusal = None;
    for (place, recipient) in to.iter().enumerate() {
        let answer = clock.step(
            socket,
            Stage::Envelope,
            connection.command(Rcpt::new(recipient.clone(), vec![])),
        );
        match answer.await {
            Ok(_) => delivered.accepted.push(place),
            Err(refused)
                if MailFailure::of(&refused).is_some_and(|failure| failure.reply.is_some()) =>
            {
                delivered.rejected.push(place);
                last_refusal = Some(refused);
            }
            Err(failure) => return Err(failure),
        }
    }
    if delivered.accepted.is_empty() {
        let nobody =
            MailFailure::at(Stage::Envelope, None).error(Failure::Permanent, codes::REFUSED);
        return Err(last_refusal.unwrap_or(nobody));
    }
    let data = clock
        .step(socket, Stage::Message, connection.command(Data))
        .await?;
    if data.code().severity != Severity::PositiveIntermediate {
        return Err(
            MailFailure::at(Stage::Protocol, None).error(Failure::Retry, codes::NOT_REACHED)
        );
    }
    let written = tokio::time::timeout(clock.limit(socket), connection.message(message)).await;
    let lost = |stage: Stage| CallError::answer_lost(MailFailure::at(stage, None).details());
    match written {
        Err(_) => Err(lost(Stage::Timeout)),
        Ok(Err(error)) if error.status().is_some() => Err(failed(Stage::Message, &error)),
        Ok(Err(error)) if error.is_timeout() => Err(lost(Stage::Timeout)),
        Ok(Err(_)) => Err(lost(Stage::Connection)),
        Ok(Ok(reply)) if reply.code().severity != Severity::PositiveCompletion => {
            Err(lost(Stage::Protocol))
        }
        Ok(Ok(_)) => Ok(delivered),
    }
}

/// `SMTPUTF8` for an address beyond ASCII and `8BITMIME` for a message beyond it, when the server knows them. A server
/// that does not refuses what it cannot carry, and the caller learns its answer.
fn mail_parameters(
    connection: &AsyncSmtpConnection,
    from: &lettre::Address,
    to: &[lettre::Address],
    message: &[u8],
) -> Vec<MailParameter> {
    let info = connection.server_info();
    let mut parameters = Vec::new();
    let beyond_ascii = |address: &lettre::Address| !AsRef::<str>::as_ref(address).is_ascii();
    let has_wide_address = beyond_ascii(from) || to.iter().any(beyond_ascii);
    if has_wide_address && info.supports_feature(Extension::SmtpUtfEight) {
        parameters.push(MailParameter::SmtpUtfEight);
    }
    if !message.is_ascii() && info.supports_feature(Extension::EightBitMime) {
        parameters.push(MailParameter::Body(MailBodyParameter::EightBitMime));
    }
    parameters
}

/// What a failure of the mail library means for the caller. Nothing was sent yet.
fn failed(stage: Stage, error: &SmtpError) -> CallError {
    if let Some(code) = error.status() {
        let reply = u16::from(code);
        let failure = MailFailure::at(stage, Some(reply));
        return match (stage, reply) {
            (Stage::Auth, 500..) => failure.error(Failure::Halt, codes::LOGIN_REFUSED),
            (Stage::Tls, _) => failure.error(Failure::Halt, codes::TLS_FAILED),
            (_, 400..500) => failure.error(Failure::Retry, codes::SERVER_BUSY),
            _ => failure.error(Failure::Permanent, codes::REFUSED),
        };
    }
    if error.is_timeout() {
        return MailFailure::at(Stage::Timeout, None).error(Failure::Retry, codes::NOT_REACHED);
    }
    if error.is_tls() || is_tls_failure(error) {
        return MailFailure::at(Stage::Tls, None).error(Failure::Halt, codes::TLS_FAILED);
    }
    if error.is_response() || error.is_client() {
        return MailFailure::at(Stage::Protocol, None).error(Failure::Retry, codes::NOT_REACHED);
    }
    MailFailure::at(Stage::Connection, None).error(Failure::Retry, codes::NOT_REACHED)
}

/// A secure connection that failed: the TLS layer reports it as data it cannot read.
fn is_tls_failure(error: &SmtpError) -> bool {
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        let io = cause.downcast_ref::<std::io::Error>();
        if io.is_some_and(|io| io.kind() == std::io::ErrorKind::InvalidData) {
            return true;
        }
        source = cause.source();
    }
    false
}
