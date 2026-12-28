// SPDX-License-Identifier: Apache-2.0
//! Mail through a mail server of the operator, over SMTP.
//!
//! The operator gives each sender an SMTP address and a `From`, in the variables the old product read: the
//! installation's in `PINLER_AUTH_SMTP_URL` and `PINLER_AUTH_EMAIL_FROM`, the alerts' in `PINLER_ALERT_EMAIL_SMTP_URL`
//! and `PINLER_ALERT_EMAIL_FROM`, or none for alerts to go out with the installation's. [`settings`] reads them as the
//! old mail library did.
//!
//! Each message is one conversation with the server, closed afterwards. A recipient the server refuses keeps the
//! message from nobody else. Nothing a server says goes into an error, which carries the stage and the number of its
//! answer only.
//!
//! A server with a certificate from the operator's own authority is trusted through `PINLER_EXTRA_CA_CERTS`, like any
//! other. The address may still turn the check off, as it could in the old product. Only the operator can write it, and
//! [`MailSmtp::advice`] warns them of it.

mod compose;
mod conversation;
mod settings;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::Capability;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_api::failure::codes;
use ever_pinler_mail_api::{Mail, Message, SenderState, Sent};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

use crate::conversation::Line;
use crate::settings::{ALERT_FROM, ALERT_URL, AUTH_FROM, AUTH_URL, Senders};

/// What the operator reads once the check of the certificate is off.
const INSTEAD: &str = "Whoever stands between Pinler and that server can read the mail on its way, with the links that \
    sign people in. For a certificate of your own company, name the file with it in PINLER_EXTRA_CA_CERTS instead: \
    https://docs.pinler.com/company-certificates";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct MailSmtp;

#[async_trait]
impl Plugin for MailSmtp {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.mail.smtp"),
            "Mail server",
            "Sends mail through a mail server of the operator, over SMTP.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn Mail>()
        .env(EnvVar::optional(AUTH_URL, "The SMTP address of the installation's mail server: smtp:, smtps: or direct:.").secret())
        .env(EnvVar::optional(AUTH_FROM, "The From of the installation's mail."))
        .env(EnvVar::optional(ALERT_URL, "The SMTP address of the mail server for alerts. Without it and its From, alerts use the installation's.").secret())
        .env(EnvVar::optional(ALERT_FROM, "The From of alerts."))
        .capability(Capability::Secrets(vec![AUTH_URL.to_owned(), ALERT_URL.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn Mail>(|host| Ok(Arc::new(SmtpMail::new(host))));
    }

    /// Set up when one sender at least can send, and never with an installation's sender that is set and of no use: the
    /// sign-in would offer its mails and none would leave. The channel of alerts checks its own sender.
    fn configured(&self, host: &HostHandle) -> Answer<()> {
        let senders = Senders::read(host.env());
        let Err(installation) = senders.installation else {
            return Ok(());
        };
        if installation.is_wrong {
            let log = installation.reason;
            return Err(CallError::permanent(codes::SENDER_NOT_SET_UP, log));
        }
        let Err(alerts) = senders.alerts else {
            return Ok(());
        };
        let mut log = installation.reason;
        if alerts.reason != log {
            log = format!("{log}, and for alerts {}", alerts.reason);
        }
        Err(CallError::halt(codes::SENDER_NOT_SET_UP, log))
    }

    /// The operator hears it at every start when an address turns the check of the certificate off.
    fn advice(&self, host: &HostHandle) -> Option<String> {
        let variables = Senders::read(host.env()).unchecked();
        if variables.is_empty() {
            return None;
        }
        let variables = variables.join(" and ");
        Some(format!(
            "the check of the mail server's certificate is off, by tls.rejectUnauthorized=false in {variables}. {INSTEAD}"
        ))
    }
}

/// The provider: the senders read once, and the host for the time.
struct SmtpMail {
    host: HostHandle,
    senders: Senders,
}

impl SmtpMail {
    fn new(host: HostHandle) -> Self {
        let senders = Senders::read(host.env());
        Self { host, senders }
    }
}

#[async_trait]
impl Mail for SmtpMail {
    async fn send(&self, call: &Call, message: Message) -> Answer<Sent> {
        message.check()?;
        let Some(sender) = self.senders.get(&message.sender) else {
            let log = format!("no sender {} is set up", message.sender);
            return Err(CallError::permanent(codes::UNKNOWN_SENDER, log));
        };
        let sender = sender.as_ref().map_err(|unusable| {
            CallError::halt(codes::SENDER_NOT_SET_UP, unusable.reason.clone())
                .person(unusable.sentence)
        })?;
        let now = self.host.now();
        let left = std::time::Duration::try_from(call.deadline - now).unwrap_or_default();
        if left.is_zero() {
            let log = "the caller stopped waiting before anything was sent";
            return Err(CallError::retry(codes::DEADLINE_PASSED, log));
        }
        let recipients = message
            .to
            .iter()
            .map(compose::address)
            .collect::<Result<Vec<_>, _>>()?;
        let message_id = match &message.message_id {
            Some(id) => id.clone(),
            None => compose::made_id(&sender.from)?,
        };
        let bytes = compose::compose(&sender.from, &message, &message_id, now)?;
        let deadline = tokio::time::Instant::now() + left;
        let line = Line {
            server: &sender.server,
            trusted: self.host.certificates(),
        };
        let delivered =
            conversation::deliver(line, &sender.from.email, &recipients, &bytes, deadline).await?;
        let pick = |places: &[usize]| {
            places
                .iter()
                .filter_map(|place| message.to.get(*place).cloned())
                .collect()
        };
        Ok(Sent {
            message_id,
            accepted: pick(&delivered.accepted),
            rejected: pick(&delivered.rejected),
        })
    }

    async fn senders(&self, _: &Call, _: Nothing) -> Answer<Vec<SenderState>> {
        let states = self
            .senders
            .all()
            .into_iter()
            .map(|(name, sender)| SenderState {
                name,
                ready: sender.is_ok(),
                problem: sender
                    .as_ref()
                    .err()
                    .map(|unusable| unusable.sentence.to_owned()),
            });
        Ok(states.collect())
    }
}
